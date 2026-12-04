<script lang="ts">
	import { goto } from '$app/navigation';
	import {
		ClipboardList,
		MapPin,
		Plus,
		ArrowRight,
		FolderKanban,
		Clock,
		Download
	} from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';
	import ExportModal from '$lib/components/ExportModal.svelte';
	import StartSubmissionModal from '$lib/components/StartSubmissionModal.svelte';
	import { listLocalDrafts, syncStateLabel, type LocalSubmissionDraft } from '$lib/drafts';
	import {
		formatDateTime,
		modeLabel,
		participationModeLabel,
		statusBadgeClass,
		statusLabel,
		submissionBadgeClass,
		submissionDisplayName,
		submissionStatusLabel
	} from '$lib/format';
	import type { ProjectSummaryResponse } from '$lib/types';

	let summary = $state<ProjectSummaryResponse | null>(null);
	let localDrafts = $state<LocalSubmissionDraft[]>([]);
	let loading = $state(false);
	let errorMessage = $state('');
	let lastLoadedPid: string | null = null;
	let exportOpen = $state(false);
	let startModalOpen = $state(false);

	$effect(() => {
		const pid = session.activeProjectId;
		if (pid && pid !== lastLoadedPid) {
			lastLoadedPid = pid;
			loadDashboard(pid);
		} else if (!pid) {
			summary = null;
			localDrafts = [];
		}
	});

	async function loadDashboard(projectId: string) {
		loading = true;
		errorMessage = '';
		try {
			const [sumRes, draftsRes] = await Promise.all([
				api.projects.summary(projectId),
				session.user ? listLocalDrafts(session.user.id, projectId) : Promise.resolve([])
			]);
			summary = sumRes;
			localDrafts = draftsRes.filter((d) => d.syncState !== 'synced');
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo cargar el resumen.';
		} finally {
			loading = false;
		}
	}

	function startNewSurvey() {
		startModalOpen = true;
	}

	const participationMode = $derived(session.activeProject?.config?.participation_mode ?? 'both');
</script>

<svelte:head>
	<title>Inicio · Territorio</title>
</svelte:head>

<div class="space-y-6">
	{#if session.loadError}
		<div
			role="alert"
			class="rounded-2xl border border-danger-border bg-danger-soft p-5 text-sm text-danger"
		>
			<p class="font-medium">{session.loadError}</p>
			<button
				type="button"
				onclick={() => session.loadProjects()}
				class="touch-target mt-3 rounded-lg border border-danger-border bg-surface px-4 text-xs font-semibold text-danger hover:bg-danger-soft"
			>
				Reintentar
			</button>
		</div>
	{:else if !session.activeProject}
		<section class="rounded-2xl border border-border bg-surface p-8 text-center shadow-(--shadow-xs)">
			<h1 class="font-display text-xl font-bold text-ink">Sin proyectos disponibles</h1>
			<p class="mt-2 text-sm text-ink-muted">
				{#if session.isAdmin}
					Crea un proyecto para comenzar a relevar encuestas y puntos en el mapa.
				{:else}
					Tu cuenta todavía no tiene proyectos asignados. Solicita acceso a un administrador.
				{/if}
			</p>
			{#if session.isAdmin}
				<a
					href="/proyectos"
					class="touch-target mt-5 inline-flex items-center gap-2 rounded-xl bg-brand px-5 text-sm font-semibold text-white transition hover:bg-brand-hover"
				>
					<FolderKanban class="h-4 w-4" aria-hidden="true" />
					<span>Ir a Proyectos</span>
				</a>
			{/if}
		</section>
	{:else}
		<!-- Project Hero -->
		<header class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
			<div class="min-w-0">
				<div class="flex flex-wrap items-center gap-2">
					<span
						class="inline-flex items-center rounded-full border px-2.5 py-0.5 text-xs font-semibold {statusBadgeClass(
							session.activeProject.status
						)}"
					>
						{statusLabel(session.activeProject.status)}
					</span>
					<span class="text-xs font-medium text-ink-subtle">
						{modeLabel(participationMode)}
					</span>
				</div>
				<h1 class="font-display mt-2 text-2xl font-bold tracking-tight text-ink sm:text-3xl">
					{session.activeProject.name}
				</h1>
				{#if session.activeProject.description}
					<p class="mt-1.5 max-w-2xl text-sm leading-relaxed text-ink-muted">
						{session.activeProject.description}
					</p>
				{/if}
			</div>

			<div class="flex flex-wrap items-center gap-2.5">
				{#if session.isAdmin}
					<button
						type="button"
						onclick={() => (exportOpen = true)}
						class="touch-target inline-flex items-center gap-2 rounded-xl border border-border bg-surface px-4 text-sm font-semibold text-ink shadow-(--shadow-xs) transition hover:bg-surface-subtle"
					>
						<Download class="h-4 w-4 text-brand" aria-hidden="true" />
						<span>Exportar</span>
					</button>
				{/if}

				{#if participationMode !== 'survey_only'}
					<a
						href="/mapa"
						class="touch-target inline-flex items-center gap-2 rounded-xl border border-border bg-surface px-4 text-sm font-semibold text-ink shadow-(--shadow-xs) transition hover:bg-surface-subtle"
					>
						<MapPin class="h-4 w-4 text-brand" aria-hidden="true" />
						<span>Abrir mapa</span>
					</a>
				{/if}

				{#if session.activeProject.status !== 'archived' && (summary?.published_form || participationMode !== 'survey_only')}
					<button
						type="button"
						onclick={startNewSurvey}
						class="touch-target inline-flex items-center gap-2 rounded-xl bg-brand px-4 text-sm font-semibold text-white shadow-(--shadow-xs) transition hover:bg-brand-hover"
					>
						<Plus class="h-4 w-4" aria-hidden="true" />
						<span>Nuevo relevamiento</span>
					</button>
				{:else if participationMode !== 'map_only' && !summary?.published_form}
					<a
						href="/encuestas"
						class="touch-target inline-flex items-center gap-2 rounded-xl bg-brand px-4 text-sm font-semibold text-white shadow-(--shadow-xs) transition hover:bg-brand-hover"
					>
						<ClipboardList class="h-4 w-4" aria-hidden="true" />
						<span>{session.isAdmin ? 'Configurar formulario' : 'Ir a encuestas'}</span>
					</a>
				{/if}
			</div>
		</header>

		{#if errorMessage}
			<div
				role="alert"
				class="rounded-xl border border-danger-border bg-danger-soft px-4 py-3 text-sm text-danger"
			>
				{errorMessage}
			</div>
		{/if}

		<!-- KPIs -->
		<section aria-label="Indicadores del proyecto" class="grid grid-cols-2 gap-3 sm:grid-cols-4 sm:gap-4">
			<div class="rounded-2xl border border-border bg-surface p-4 shadow-(--shadow-xs)">
				<p class="text-xs font-medium text-ink-muted">Relevamientos</p>
				<p class="font-display tabular-nums mt-1.5 text-2xl font-bold tracking-tight text-ink sm:text-3xl">
					{loading && !summary ? '—' : (summary?.submissions_total ?? 0)}
				</p>
				<p class="mt-1 text-xs font-medium text-brand">
					{summary ? `${summary.submissions_finalized} finalizados` : 'Cargando…'}
				</p>
			</div>

			<div class="rounded-2xl border border-border bg-surface p-4 shadow-(--shadow-xs)">
				<p class="text-xs font-medium text-ink-muted">Encuestas</p>
				<p class="font-display tabular-nums mt-1.5 text-2xl font-bold tracking-tight text-ink sm:text-3xl">
					{loading && !summary ? '—' : (summary?.surveys_count ?? 0)}
				</p>
				<p class="mt-1 truncate text-xs text-ink-subtle">
					{summary?.published_form
						? `v${summary.published_form.version_number} publicada`
						: 'Sin formulario publicado'}
				</p>
			</div>

			<div class="rounded-2xl border border-border bg-surface p-4 shadow-(--shadow-xs)">
				<p class="text-xs font-medium text-ink-muted">Puntos en mapa</p>
				<p class="font-display tabular-nums mt-1.5 text-2xl font-bold tracking-tight text-ink sm:text-3xl">
					{loading && !summary ? '—' : (summary?.features_count ?? 0)}
				</p>
				<p class="mt-1 text-xs text-ink-subtle">Georreferenciados</p>
			</div>

			<div class="rounded-2xl border border-border bg-surface p-4 shadow-(--shadow-xs)">
				<p class="text-xs font-medium text-ink-muted">Fotografías</p>
				<p class="font-display tabular-nums mt-1.5 text-2xl font-bold tracking-tight text-ink sm:text-3xl">
					{loading && !summary ? '—' : (summary?.photos_count ?? 0)}
				</p>
				<p class="mt-1 text-xs text-ink-subtle">
					{session.activeProject.member_count} integrantes
				</p>
			</div>
		</section>

		<!-- Local unsynced drafts if present -->
		{#if localDrafts.length > 0}
			<section
				aria-labelledby="local-drafts-heading"
				class="rounded-2xl border border-[#e7c9ae] bg-accent-soft/60 p-4 sm:p-5"
			>
				<div class="flex items-center justify-between gap-2">
					<h2 id="local-drafts-heading" class="font-display flex items-center gap-2 text-sm font-bold text-accent">
						<Clock class="h-4 w-4" aria-hidden="true" />
						<span>Borradores locales pendientes ({localDrafts.length})</span>
					</h2>
					<a href="/encuestas" class="text-xs font-semibold text-accent hover:underline">
						Ver todos
					</a>
				</div>
				<ul class="mt-3 space-y-2">
					{#each localDrafts.slice(0, 3) as draft (draft.id)}
						<li class="flex items-center justify-between gap-3 rounded-xl border border-[#e7c9ae]/70 bg-surface px-3.5 py-2.5">
							<div class="min-w-0">
								<p class="truncate text-sm font-semibold text-ink">{draft.formTitle}</p>
								<p class="text-xs text-ink-muted">
									{syncStateLabel(draft.syncState)} · {formatDateTime(draft.updatedAt)}
								</p>
							</div>
							<a
								href={`/encuestas/relevamiento?id=${encodeURIComponent(draft.id)}&fv=${encodeURIComponent(draft.formVersionId)}`}
								class="touch-target inline-flex shrink-0 items-center gap-1 rounded-lg border border-border bg-canvas px-3 text-xs font-semibold text-ink hover:bg-surface-subtle"
							>
								<span>Continuar</span>
								<ArrowRight class="h-3.5 w-3.5" aria-hidden="true" />
							</a>
						</li>
					{/each}
				</ul>
			</section>
		{/if}

		<!-- Recent Activity -->
		<section
			aria-labelledby="recent-activity-heading"
			class="overflow-hidden rounded-2xl border border-border bg-surface shadow-(--shadow-xs)"
		>
			<div class="flex items-center justify-between gap-2 border-b border-border px-5 py-4">
				<h2 id="recent-activity-heading" class="font-display text-base font-bold text-ink">
					Actividad reciente
				</h2>
				<a
					href="/encuestas"
					class="text-xs font-semibold text-brand hover:underline"
				>
					Ver relevamientos
				</a>
			</div>

			{#if !summary || summary.recent_submissions.length === 0}
				<div class="px-5 py-10 text-center">
					<p class="text-sm font-medium text-ink">Todavía no hay relevamientos en este proyecto</p>
					<p class="mt-1 text-xs text-ink-muted">
						Inicia una encuesta o añade puntos directamente en el mapa.
					</p>
				</div>
			{:else}
				<div class="table-wrap">
					<table class="w-full border-collapse text-left text-sm">
						<thead>
							<tr class="border-b border-border bg-canvas/60 text-[11px] font-semibold tracking-wider text-ink-subtle uppercase">
								<th scope="col" class="px-5 py-3">Registro</th>
								<th scope="col" class="px-4 py-3">Modalidad</th>
								<th scope="col" class="px-4 py-3">Estado</th>
								<th scope="col" class="px-4 py-3">Actualizado</th>
								<th scope="col" class="px-5 py-3 text-right">Acción</th>
							</tr>
						</thead>
						<tbody class="divide-y divide-border">
							{#each summary.recent_submissions as item (item.id)}
								<tr class="transition hover:bg-canvas/50">
									<td class="px-5 py-3.5">
										<p class="font-semibold text-ink">
											{submissionDisplayName(item.code, item.label)}
										</p>
										<p class="text-xs text-ink-muted">
											{item.form_title ?? 'Sin encuesta aún'} · {item.facilitator_name}
											{#if item.feature_count > 0}
												· {item.feature_count} {item.feature_count === 1 ? 'punto' : 'puntos'}
											{/if}
										</p>
									</td>
									<td class="px-4 py-3.5 text-xs text-ink-muted">
										{participationModeLabel(item.participation_mode)}
									</td>
									<td class="px-4 py-3.5">
										<span
											class="inline-flex items-center rounded-full border px-2.5 py-0.5 text-xs font-semibold {submissionBadgeClass(
												item.status
											)}"
										>
											{submissionStatusLabel(item.status)}
										</span>
									</td>
									<td class="tabular-nums px-4 py-3.5 text-xs text-ink-muted">
										{formatDateTime(item.updated_at)}
									</td>
									<td class="px-5 py-3.5 text-right">
										<a
											href={item.form_title
												? `/encuestas/relevamiento?id=${encodeURIComponent(item.id)}`
												: `/mapa?submission=${encodeURIComponent(item.id)}`}
											class="inline-flex items-center gap-1 rounded-lg border border-border bg-canvas px-3 py-1.5 text-xs font-semibold text-ink transition hover:bg-surface-subtle"
										>
											<span>Abrir</span>
											<ArrowRight class="h-3 w-3" aria-hidden="true" />
										</a>
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		</section>

		{#if session.isAdmin}
			<ExportModal
				bind:open={exportOpen}
				projectId={session.activeProject.id}
				projectName={session.activeProject.name}
			/>
		{/if}

		<StartSubmissionModal
			bind:open={startModalOpen}
			projectId={session.activeProject.id}
			publishedFormVersionId={summary?.published_form?.form_version_id ?? null}
			participationMode={participationMode}
		/>
	{/if}
</div>
