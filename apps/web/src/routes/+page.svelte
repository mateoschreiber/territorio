<script lang="ts">
	import {
		FolderKanban,
		Users,
		ClipboardList,
		MapPin,
		BarChart3,
		ArrowRight,
		CheckCircle2,
		Clock
	} from '@lucide/svelte';
	import { session } from '$lib/session.svelte';
	import { formatDate, modeLabel, roleLabel, statusBadgeClass, statusLabel } from '$lib/format';

	function onSelectProject(event: Event) {
		const target = event.currentTarget as HTMLSelectElement;
		session.selectProject(target.value || null);
	}
</script>

<svelte:head>
	<title>Inicio · Territorio</title>
</svelte:head>

<div class="space-y-6">
	<header class="flex flex-col gap-2 sm:flex-row sm:items-end sm:justify-between">
		<div>
			<p class="text-xs font-semibold tracking-wide text-brand uppercase">
				{session.user ? roleLabel(session.user.role) : ''}
			</p>
			<h1 class="mt-0.5 text-2xl font-semibold tracking-tight text-ink">
				Hola, {session.user?.display_name}
			</h1>
			<p class="mt-1 text-sm text-ink-muted">
				Selecciona el proyecto de trabajo para organizar las actividades del equipo.
			</p>
		</div>
	</header>

	<!-- Active project card + mobile selector -->
	<section
		aria-labelledby="active-project-heading"
		class="rounded-xl border border-border bg-surface p-4 shadow-xs sm:p-6"
	>
		<div class="flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
			<div class="min-w-0 flex-1">
				<h2 id="active-project-heading" class="text-xs font-semibold tracking-wide text-ink-muted uppercase">
					Proyecto activo
				</h2>

				{#if session.loadError}
					<div
						role="alert"
						class="mt-3 rounded-lg border border-danger-border bg-danger-soft px-3.5 py-2.5 text-sm text-danger"
					>
						<p>{session.loadError}</p>
						<button
							type="button"
							onclick={() => session.loadProjects()}
							class="mt-2 rounded-md border border-danger-border bg-surface px-3 py-1 text-xs font-semibold text-danger hover:bg-danger-soft"
						>
							Reintentar
						</button>
					</div>
				{:else if session.projects.length === 0}
					<p class="mt-2 text-base font-medium text-ink">Sin proyectos disponibles</p>
					<p class="mt-1 text-sm text-ink-muted">
						{#if session.isAdmin}
							Aún no creaste proyectos. Crea uno nuevo desde la sección Proyectos.
						{:else}
							Tu cuenta todavía no tiene proyectos asignados. Solicita acceso a un administrador.
						{/if}
					</p>
				{:else if session.activeProject}
					<div class="mt-2 flex flex-wrap items-center gap-2">
						<p class="text-lg font-semibold text-ink">{session.activeProject.name}</p>
						<span
							class="inline-flex items-center rounded-full border px-2.5 py-0.5 text-xs font-medium {statusBadgeClass(
								session.activeProject.status
							)}"
						>
							{statusLabel(session.activeProject.status)}
						</span>
					</div>
					{#if session.activeProject.description}
						<p class="mt-2 text-sm leading-relaxed text-ink-muted">
							{session.activeProject.description}
						</p>
					{/if}
					<dl class="mt-4 flex flex-wrap gap-x-6 gap-y-2 text-xs text-ink-muted">
						<div>
							<dt class="inline font-medium text-ink">Modalidad:</dt>
							<dd class="ml-1 inline">
								{modeLabel(session.activeProject.config?.participation_mode)}
							</dd>
						</div>
						<div>
							<dt class="inline font-medium text-ink">Equipo asignado:</dt>
							<dd class="ml-1 inline tabular-nums">{session.activeProject.member_count}</dd>
						</div>
						<div>
							<dt class="inline font-medium text-ink">Creado:</dt>
							<dd class="ml-1 inline">{formatDate(session.activeProject.created_at)}</dd>
						</div>
					</dl>
				{/if}
			</div>

			{#if session.projects.length > 0}
				<div class="w-full sm:w-64">
					<label for="home-project-select" class="mb-1.5 block text-xs font-medium text-ink-muted">
						Cambiar proyecto activo
					</label>
					<select
						id="home-project-select"
						value={session.activeProjectId ?? ''}
						onchange={onSelectProject}
						class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm font-medium text-ink focus:border-brand focus:bg-surface"
					>
						{#each session.projects as project (project.id)}
							<option value={project.id}>
								{project.name} ({statusLabel(project.status)})
							</option>
						{/each}
					</select>
				</div>
			{/if}
		</div>

		<div class="mt-5 flex flex-wrap gap-3 border-t border-border pt-4">
			{#if session.activeProject}
				<a
					href="/encuestas"
					class="touch-target inline-flex items-center gap-2 rounded-lg bg-brand px-4 text-sm font-medium text-white transition hover:bg-brand-hover"
				>
					<ClipboardList class="h-4 w-4" aria-hidden="true" />
					<span>Ir a encuestas</span>
					<ArrowRight class="h-4 w-4" aria-hidden="true" />
				</a>
			{/if}

			<a
				href="/proyectos"
				class="touch-target inline-flex items-center gap-2 rounded-lg border border-border bg-canvas px-4 text-sm font-medium text-ink transition hover:bg-surface-subtle"
			>
				<FolderKanban class="h-4 w-4" aria-hidden="true" />
				<span>{session.isAdmin ? 'Gestionar proyectos' : 'Ver mis proyectos'}</span>
			</a>

			{#if session.isAdmin}
				<a
					href="/cuentas"
					class="touch-target inline-flex items-center gap-2 rounded-lg border border-border bg-canvas px-4 text-sm font-medium text-ink transition hover:bg-surface-subtle"
				>
					<Users class="h-4 w-4" aria-hidden="true" />
					<span>Administrar cuentas</span>
				</a>
			{/if}
		</div>
	</section>

	<!-- Honest phase status -->
	<section aria-labelledby="modules-heading" class="space-y-3">
		<div class="flex items-baseline justify-between gap-2">
			<h2 id="modules-heading" class="text-base font-semibold text-ink">
				Módulos de la plataforma
			</h2>
			<span class="text-xs text-ink-muted">Fases 0–2 operativas</span>
		</div>

		<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
			<div class="rounded-xl border border-brand-border bg-surface p-4">
				<div class="flex items-center justify-between gap-2">
					<span class="inline-flex items-center gap-1.5 text-sm font-semibold text-ink">
						<CheckCircle2 class="h-4 w-4 text-brand" aria-hidden="true" />
						Proyectos y accesos
					</span>
					<span class="rounded-full bg-brand-soft px-2 py-0.5 text-[11px] font-medium text-brand">
						Disponible
					</span>
				</div>
				<p class="mt-2 text-xs leading-relaxed text-ink-muted">
					Aislamiento por proyecto, clonación de configuración básica, archivo y control de cuentas
					exclusivo para administradores.
				</p>
			</div>

			<a
				href="/encuestas"
				class="block rounded-xl border border-brand-border bg-surface p-4 transition hover:border-brand"
			>
				<div class="flex items-center justify-between gap-2">
					<span class="inline-flex items-center gap-1.5 text-sm font-semibold text-ink">
						<CheckCircle2 class="h-4 w-4 text-brand" aria-hidden="true" />
						Encuestas versionadas
					</span>
					<span class="rounded-full bg-brand-soft px-2 py-0.5 text-[11px] font-medium text-brand">
						Disponible
					</span>
				</div>
				<p class="mt-2 text-xs leading-relaxed text-ink-muted">
					Constructor visual, publicación inmutable, plantilla de referencia Villa Cándida y
					borradores locales (Dexie) y en servidor.
				</p>
			</a>

			<div class="rounded-xl border border-border bg-surface/70 p-4">
				<div class="flex items-center justify-between gap-2">
					<span class="inline-flex items-center gap-1.5 text-sm font-semibold text-ink-muted">
						<MapPin class="h-4 w-4" aria-hidden="true" />
						Mapa, GPS y fotos
					</span>
					<span
						class="inline-flex items-center gap-1 rounded-full border border-border bg-canvas px-2 py-0.5 text-[11px] font-medium text-ink-muted"
					>
						<Clock class="h-3 w-3" aria-hidden="true" />
						Pendiente · F3
					</span>
				</div>
				<p class="mt-2 text-xs leading-relaxed text-ink-muted">
					Captura georreferenciada con MapLibre, categorías configurables por proyecto y evidencias
					fotográficas privadas.
				</p>
			</div>

			<div class="rounded-xl border border-border bg-surface/70 p-4 sm:col-span-2 lg:col-span-3">
				<div class="flex flex-wrap items-center justify-between gap-2">
					<span class="inline-flex items-center gap-1.5 text-sm font-semibold text-ink-muted">
						<BarChart3 class="h-4 w-4" aria-hidden="true" />
						Revisión, estadísticas y exportación GIS (GeoPackage / QGIS)
					</span>
					<span
						class="inline-flex items-center gap-1 rounded-full border border-border bg-canvas px-2 py-0.5 text-[11px] font-medium text-ink-muted"
					>
						<Clock class="h-3 w-3" aria-hidden="true" />
						Pendiente · F4–F5
					</span>
				</div>
				<p class="mt-2 text-xs leading-relaxed text-ink-muted">
					Sincronización tolerante a cortes, auditoría de correcciones, agregaciones SQL con ECharts
					y exportación a GeoJSON, CSV, Excel y GeoPackage.
				</p>
			</div>
		</div>
	</section>
</div>
