<script lang="ts">
	import { goto } from '$app/navigation';
	import {
		Plus,
		FileText,
		ClipboardList,
		RefreshCw,
		Trash2,
		Eye,
		CheckCircle2,
		AlertCircle,
		Lock,
		Layers,
		ArrowRight,
		Download,
		MapPin
	} from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';
	import ExportModal from '$lib/components/ExportModal.svelte';
	import ModalDialog from '$lib/components/ModalDialog.svelte';
	import StartSubmissionModal from '$lib/components/StartSubmissionModal.svelte';
	import {
		formatDate,
		submissionBadgeClass,
		submissionDisplayName,
		submissionStatusLabel
	} from '$lib/format';
	import {
		clearProjectLocalDrafts,
		deleteLocalDraft,
		listLocalDrafts,
		markDraftSynced,
		syncStateLabel,
		type LocalSubmissionDraft
	} from '$lib/drafts';
	import type {
		FormDetailResponse,
		FormListItemDto,
		FormQuestion,
		FormSchema,
		FormVersionDto,
		QuestionType,
		SubmissionListItemDto,
		SubmissionStatus
	} from '$lib/types';

	let activeTab = $state<'relevamientos' | 'formularios'>('relevamientos');
	let forms = $state<FormListItemDto[]>([]);
	let submissions = $state<SubmissionListItemDto[]>([]);
	let localDrafts = $state<LocalSubmissionDraft[]>([]);
	let statusFilter = $state<SubmissionStatus | ''>('');
	let selectedFormIdForNew = $state('');

	let loading = $state(false);
	let busy = $state(false);
	let errorMessage = $state('');
	let successMessage = $state('');

	// Form builder state (Admin)
	let selectedFormDetail = $state<FormDetailResponse | null>(null);
	let selectedVersionId = $state('');
	let editTitle = $state('');
	let editDescription = $state('');
	let editSchema = $state<FormSchema>({ sections: [] });
	let showPreview = $state(false);
	let confirmPublish = $state(false);
	let confirmDiscardDraftId = $state<string | null>(null);
	let deleteTargetSub = $state<SubmissionListItemDto | null>(null);
	let purgeModalOpen = $state(false);
	let purgeConfirmText = $state('');
	let exportOpen = $state(false);
	let startModalOpen = $state(false);

	let lastLoadedProjectId: string | null = null;

	$effect(() => {
		const pid = session.activeProjectId;
		if (pid && pid !== lastLoadedProjectId) {
			lastLoadedProjectId = pid;
			selectedFormDetail = null;
			loadAll(pid);
		}
	});

	async function loadAll(projectId: string) {
		loading = true;
		errorMessage = '';
		try {
			const [formsRes, subsRes, draftsRes] = await Promise.all([
				api.forms.list(projectId),
				api.submissions.list(projectId, statusFilter),
				session.user ? listLocalDrafts(session.user.id, projectId) : Promise.resolve([])
			]);
			forms = formsRes.forms;
			submissions = subsRes.submissions;
			localDrafts = draftsRes;
			const firstPublished = forms.find((f) => f.published_version !== null);
			selectedFormIdForNew = firstPublished?.published_version?.id ?? '';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'Error cargando encuestas.';
		} finally {
			loading = false;
		}
	}

	async function refreshSubmissions(projectId: string) {
		try {
			const res = await api.submissions.list(projectId, statusFilter);
			submissions = res.submissions;
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'Error filtrando registros.';
		}
	}

	function startNewSubmission() {
		if (!session.activeProjectId) return;
		startModalOpen = true;
	}

	async function retryDraftSync(draft: LocalSubmissionDraft) {
		if (!session.activeProjectId) return;
		busy = true;
		errorMessage = '';
		try {
			const hasLocalVoluntary =
				Boolean(draft.voluntaryData?.nombre_o_alias?.trim()) ||
				Boolean(draft.voluntaryData?.contacto?.trim()) ||
				Boolean(draft.voluntaryData?.referencia_barrial?.trim());
			const res = await api.submissions.upsert(session.activeProjectId, draft.id, {
				form_version_id: draft.formVersionId,
				participation_mode: draft.participationMode,
				started: true,
				label: draft.label,
				answers: draft.answers,
				...(draft.participationMode === 'anonymous'
					? { voluntary_data: null }
					: hasLocalVoluntary
						? { voluntary_data: draft.voluntaryData }
						: {}),
				expected_revision: draft.serverRevision ?? undefined
			});
			await markDraftSynced(draft.id, res.submission.revision, true);
			successMessage = 'Borrador sincronizado con el servidor.';
			await loadAll(session.activeProjectId);
		} catch (err) {
			if (err instanceof ApiClientError && err.status === 409) {
				errorMessage = 'Conflicto de cambios. Abre el borrador para resolverlo sin perder tus datos.';
			} else {
				errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo sincronizar el borrador.';
			}
		} finally {
			busy = false;
		}
	}

	async function discardLocalDraft(id: string) {
		await deleteLocalDraft(id);
		confirmDiscardDraftId = null;
		if (session.activeProjectId && session.user) {
			localDrafts = await listLocalDrafts(session.user.id, session.activeProjectId);
		}
	}

	async function handleDeleteSubmission() {
		const pid = session.activeProjectId;
		if (!pid || !deleteTargetSub || busy) return;
		busy = true;
		errorMessage = '';
		successMessage = '';
		try {
			const target = deleteTargetSub;
			await api.submissions.remove(pid, target.id);
			await deleteLocalDraft(target.id);
			if (session.activeSubmissionId === target.id) {
				session.setActiveSubmission(null);
			}
			deleteTargetSub = null;
			successMessage = `${submissionDisplayName(target.code, target.label)} eliminado.`;
			await loadAll(pid);
		} catch (err) {
			errorMessage =
				err instanceof ApiClientError ? err.message : 'No se pudo eliminar el relevamiento.';
		} finally {
			busy = false;
		}
	}

	async function handlePurgeSubmissions(event: SubmitEvent) {
		event.preventDefault();
		const pid = session.activeProjectId;
		if (!pid || purgeConfirmText.trim().toUpperCase() !== 'BORRAR' || busy) return;
		busy = true;
		errorMessage = '';
		successMessage = '';
		try {
			const res = await api.submissions.purge(pid);
			if (session.user) {
				await clearProjectLocalDrafts(session.user.id, pid);
			}
			session.setActiveSubmission(null);
			purgeModalOpen = false;
			purgeConfirmText = '';
			successMessage = `Se vaciaron ${res.deleted_submissions} relevamiento(s), ${res.deleted_features} punto(s) y ${res.deleted_files} archivo(s). Tus formularios y categorías siguen intactos.`;
			await loadAll(pid);
		} catch (err) {
			errorMessage =
				err instanceof ApiClientError ? err.message : 'No se pudieron vaciar las respuestas.';
		} finally {
			busy = false;
		}
	}

	// --- Admin Form Builder ---
	async function createForm() {
		if (!session.activeProjectId) return;
		busy = true;
		errorMessage = '';
		successMessage = '';
		try {
			const detail = await api.forms.create(session.activeProjectId, {
				title: 'Nuevo formulario de encuesta'
			});
			await loadAll(session.activeProjectId);
			loadFormIntoEditor(detail);
			activeTab = 'formularios';
			successMessage = 'Formulario borrador creado.';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo crear el formulario.';
		} finally {
			busy = false;
		}
	}

	async function openFormEditor(formId: string) {
		if (!session.activeProjectId) return;
		busy = true;
		errorMessage = '';
		try {
			const detail = await api.forms.get(session.activeProjectId, formId);
			loadFormIntoEditor(detail);
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'Error cargando formulario.';
		} finally {
			busy = false;
		}
	}

	function loadFormIntoEditor(detail: FormDetailResponse) {
		selectedFormDetail = detail;
		editTitle = detail.form.title;
		editDescription = detail.form.description;
		const draft = detail.versions.find((v) => v.status === 'draft');
		const target = draft ?? detail.versions[0];
		if (target) {
			selectVersion(target);
		}
	}

	function selectVersion(ver: FormVersionDto) {
		selectedVersionId = ver.id;
		editSchema = structuredClone(ver.schema_json);
		showPreview = false;
		confirmPublish = false;
	}

	const currentVersion = $derived(
		selectedFormDetail?.versions.find((v) => v.id === selectedVersionId) ?? null
	);
	const isDraftEditable = $derived(currentVersion?.status === 'draft');

	async function saveDraftVersion() {
		if (!session.activeProjectId || !selectedFormDetail || !currentVersion || !isDraftEditable) return;
		busy = true;
		errorMessage = '';
		successMessage = '';
		try {
			await api.forms.updateVersion(
				session.activeProjectId,
				selectedFormDetail.form.id,
				currentVersion.id,
				{
					title: editTitle,
					description: editDescription,
					schema_json: editSchema
				}
			);
			const refreshed = await api.forms.get(session.activeProjectId, selectedFormDetail.form.id);
			loadFormIntoEditor(refreshed);
			await loadAll(session.activeProjectId);
			successMessage = 'Borrador de formulario guardado.';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'Error guardando borrador.';
		} finally {
			busy = false;
		}
	}

	async function publishCurrentVersion() {
		if (!session.activeProjectId || !selectedFormDetail || !currentVersion) return;
		busy = true;
		errorMessage = '';
		successMessage = '';
		try {
			await api.forms.updateVersion(
				session.activeProjectId,
				selectedFormDetail.form.id,
				currentVersion.id,
				{ title: editTitle, description: editDescription, schema_json: editSchema }
			);
			await api.forms.publishVersion(
				session.activeProjectId,
				selectedFormDetail.form.id,
				currentVersion.id
			);
			confirmPublish = false;
			const refreshed = await api.forms.get(session.activeProjectId, selectedFormDetail.form.id);
			loadFormIntoEditor(refreshed);
			await loadAll(session.activeProjectId);
			successMessage = 'Versión publicada (inmutable) y lista para relevamiento.';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo publicar la versión.';
		} finally {
			busy = false;
		}
	}

	async function createNewDraftFromVersion(sourceVersionId: string) {
		if (!session.activeProjectId || !selectedFormDetail) return;
		busy = true;
		errorMessage = '';
		successMessage = '';
		try {
			await api.forms.createVersion(
				session.activeProjectId,
				selectedFormDetail.form.id,
				sourceVersionId
			);
			const refreshed = await api.forms.get(session.activeProjectId, selectedFormDetail.form.id);
			loadFormIntoEditor(refreshed);
			await loadAll(session.activeProjectId);
			successMessage = 'Nueva versión borrador creada sin alterar la versión publicada.';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo crear la versión.';
		} finally {
			busy = false;
		}
	}

	function addSection() {
		const idx = editSchema.sections.length + 1;
		editSchema.sections = [
			...editSchema.sections,
			{
				id: `sec_${idx}_${Math.random().toString(36).slice(2, 6)}`,
				title: `Sección ${idx}`,
				questions: []
			}
		];
	}

	function removeSection(idx: number) {
		editSchema.sections = editSchema.sections.filter((_, i) => i !== idx);
	}

	function addQuestion(secIdx: number) {
		const sec = editSchema.sections[secIdx];
		const qNum = sec.questions.length + 1;
		const newQ: FormQuestion = {
			id: `preg_${secIdx + 1}_${qNum}_${Math.random().toString(36).slice(2, 6)}`,
			label: 'Nueva pregunta',
			question_type: 'short_text',
			required: false,
			options: [],
			allow_other: false
		};
		sec.questions = [...sec.questions, newQ];
	}

	function removeQuestion(secIdx: number, qIdx: number) {
		const sec = editSchema.sections[secIdx];
		sec.questions = sec.questions.filter((_, i) => i !== qIdx);
	}

	function handleQuestionTypeChange(q: FormQuestion, nextType: QuestionType) {
		q.question_type = nextType;
		if (['single_choice', 'multi_choice', 'select'].includes(nextType) && (!q.options || q.options.length === 0)) {
			q.options = [
				{ id: 'opcion_1', label: 'Opción 1' },
				{ id: 'opcion_2', label: 'Opción 2' }
			];
		}
		if (nextType === 'scale') {
			q.scale_min = q.scale_min ?? 1;
			q.scale_max = q.scale_max ?? 5;
			q.scale_min_label = q.scale_min_label ?? 'Bajo';
			q.scale_max_label = q.scale_max_label ?? 'Alto';
		}
	}

	function addOption(q: FormQuestion) {
		const list = q.options ?? [];
		q.options = [
			...list,
			{ id: `opt_${list.length + 1}_${Math.random().toString(36).slice(2, 5)}`, label: `Opción ${list.length + 1}` }
		];
	}

	function priorQuestions(sIdx: number, qIdx: number): FormQuestion[] {
		const list: FormQuestion[] = [];
		for (let si = 0; si <= sIdx; si++) {
			const qs = editSchema.sections[si]?.questions ?? [];
			const end = si === sIdx ? qIdx : qs.length;
			for (let qi = 0; qi < end; qi++) {
				list.push(qs[qi]);
			}
		}
		return list;
	}

	function setConditionTarget(q: FormQuestion, targetId: string, priors: FormQuestion[]) {
		if (!targetId) {
			q.condition = null;
			return;
		}
		const target = priors.find((p) => p.id === targetId);
		const defaultOp = target?.question_type === 'multi_choice' ? 'includes' : 'eq';
		const defaultVal =
			target?.question_type === 'boolean'
				? true
				: target?.options?.[0]?.id ?? '';
		q.condition = { question_id: targetId, operator: defaultOp, value: defaultVal };
	}
</script>

<svelte:head>
	<title>Encuestas · Territorio</title>
</svelte:head>

{#if !session.activeProject}
	<section class="rounded-xl border border-border bg-surface p-6 text-center">
		<p class="text-base font-semibold text-ink">Selecciona un proyecto activo</p>
		<p class="mt-1 text-sm text-ink-muted">
			Para crear o completar encuestas, primero elige un proyecto en la barra lateral o en Proyectos.
		</p>
		<a
			href="/proyectos"
			class="touch-target mt-4 inline-flex items-center gap-2 rounded-lg bg-brand px-4 text-sm font-medium text-white"
		>
			Ir a Proyectos
		</a>
	</section>
{:else}
	<div class="space-y-5">
		<header class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
			<div>
				<h1 class="font-display text-2xl font-bold tracking-tight text-ink">Encuestas</h1>
				<p class="mt-0.5 text-sm text-ink-muted">
					{session.activeProject.name}
				</p>
			</div>

			{#if session.isAdmin}
				<div class="flex flex-wrap items-center gap-2">
					<button
						type="button"
						onclick={() => (exportOpen = true)}
						class="touch-target inline-flex items-center gap-1.5 rounded-xl border border-border bg-surface px-3.5 text-sm font-semibold text-ink shadow-(--shadow-xs) transition hover:bg-surface-subtle"
					>
						<Download class="h-4 w-4 text-brand" aria-hidden="true" />
						<span>Exportar</span>
					</button>

					<div class="flex rounded-xl border border-border bg-surface p-1 shadow-(--shadow-xs)" role="tablist">
					<button
						type="button"
						role="tab"
						aria-selected={activeTab === 'relevamientos'}
						onclick={() => (activeTab = 'relevamientos')}
						class="touch-target rounded-lg px-4 text-sm font-semibold transition {activeTab === 'relevamientos'
							? 'bg-brand text-white'
							: 'text-ink-muted hover:text-ink'}"
					>
						Relevamientos
					</button>
					<button
						type="button"
						role="tab"
						aria-selected={activeTab === 'formularios'}
						onclick={() => (activeTab = 'formularios')}
						class="touch-target rounded-lg px-4 text-sm font-semibold transition {activeTab === 'formularios'
							? 'bg-brand text-white'
							: 'text-ink-muted hover:text-ink'}"
					>
						Constructor
					</button>
				</div>
				</div>
			{/if}
		</header>

		{#if errorMessage}
			<div
				role="alert"
				class="flex items-start gap-2.5 rounded-lg border border-danger-border bg-danger-soft px-4 py-3 text-sm text-danger"
			>
				<AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
				<span>{errorMessage}</span>
			</div>
		{/if}

		{#if successMessage}
			<div
				role="status"
				aria-live="polite"
				class="flex items-start gap-2.5 rounded-lg border border-brand-border bg-brand-soft px-4 py-3 text-sm text-brand"
			>
				<CheckCircle2 class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
				<span>{successMessage}</span>
			</div>
		{/if}

		{#if activeTab === 'relevamientos'}
			<!-- Nuevo relevamiento -->
			<section class="rounded-xl border border-brand-border bg-surface p-4 shadow-xs sm:p-5">
				<div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
					<div>
						<h2 class="text-base font-semibold text-ink">Nuevo relevamiento en campo</h2>
						<p class="mt-0.5 text-xs text-ink-muted">
							Modalidad por defecto: anónima (datos voluntarios opcionales). Se guarda primero en este dispositivo.
						</p>
					</div>

					{#if session.activeProject.status === 'archived'}
						<span class="rounded-xl border border-border bg-surface-subtle px-3.5 py-2 text-xs font-medium text-ink-muted">
							Proyecto archivado (solo lectura)
						</span>
					{:else if !selectedFormIdForNew && session.activeProject.config?.participation_mode === 'survey_only'}
						{#if session.isAdmin}
							<div class="flex flex-wrap gap-2">
								<button
									type="button"
									disabled={busy}
									onclick={() => createForm()}
									class="touch-target inline-flex items-center gap-2 rounded-xl bg-brand px-4 text-xs font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
								>
									<Plus class="h-4 w-4" aria-hidden="true" />
									<span>Crear formulario</span>
								</button>
								<button
									type="button"
									onclick={() => (activeTab = 'formularios')}
									class="touch-target inline-flex items-center gap-2 rounded-xl border border-border bg-canvas px-4 text-xs font-semibold text-ink hover:bg-surface-subtle"
								>
									<span>Ir al constructor</span>
								</button>
							</div>
						{:else}
							<span class="rounded-xl border border-border bg-surface-subtle px-3.5 py-2 text-xs font-medium text-ink-muted">
								Sin formulario publicado aún
							</span>
						{/if}
					{:else}
						<div class="flex flex-col gap-2 sm:flex-row sm:items-center">
							{#if forms.filter((f) => f.published_version).length > 1}
								<select
									bind:value={selectedFormIdForNew}
									aria-label="Seleccionar formulario publicado"
									class="touch-target rounded-lg border border-border bg-canvas px-3 text-sm text-ink"
								>
									{#each forms.filter((f) => f.published_version) as f (f.id)}
										<option value={f.published_version?.id}>
											{f.title} (v{f.published_version?.version_number})
										</option>
									{/each}
								</select>
							{/if}
							<button
								type="button"
								onclick={startNewSubmission}
								class="touch-target inline-flex items-center justify-center gap-2 rounded-lg bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover"
							>
								<Plus class="h-4 w-4" aria-hidden="true" />
								<span>Iniciar relevamiento</span>
							</button>
						</div>
					{/if}
				</div>
			</section>

			<!-- Borradores locales en IndexedDB -->
			{#if localDrafts.length > 0}
				<section class="space-y-3">
					<h2 class="text-sm font-semibold tracking-wide text-ink-muted uppercase">
						Borradores en este dispositivo ({localDrafts.length})
					</h2>
					<div class="grid gap-3">
						{#each localDrafts as draft (draft.id)}
							<article class="rounded-xl border border-border bg-surface p-4 shadow-xs">
								<div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
									<div class="min-w-0">
										<div class="flex flex-wrap items-center gap-2">
											<span class="text-sm font-semibold text-ink">
												{draft.formTitle} (v{draft.versionNumber})
											</span>
											<span class="rounded-full border border-border bg-canvas px-2.5 py-0.5 text-xs font-medium text-ink-muted">
												{syncStateLabel(draft.syncState)}
											</span>
										</div>
										<p class="mt-1 text-xs text-ink-muted">
											Modalidad: {draft.participationMode === 'voluntary' ? 'Voluntaria' : 'Anónima'} ·
											Actualizado: {formatDate(draft.updatedAt)}
										</p>
										{#if draft.lastError}
											<p class="mt-1 text-xs text-danger">{draft.lastError}</p>
										{/if}
									</div>

									<div class="flex flex-wrap gap-2">
										<a
											href="/encuestas/relevamiento?id={encodeURIComponent(draft.id)}"
											class="touch-target inline-flex items-center gap-1.5 rounded-lg bg-brand px-3.5 text-xs font-semibold text-white hover:bg-brand-hover"
										>
											<span>Continuar</span>
											<ArrowRight class="h-3.5 w-3.5" aria-hidden="true" />
										</a>
										{#if draft.syncState !== 'synced'}
											<button
												type="button"
												disabled={busy}
												onclick={() => retryDraftSync(draft)}
												class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-ink hover:bg-surface-subtle"
											>
												<RefreshCw class="h-3.5 w-3.5" aria-hidden="true" />
												<span>Reintentar</span>
											</button>
										{/if}
										{#if confirmDiscardDraftId === draft.id}
											<button
												type="button"
												onclick={() => discardLocalDraft(draft.id)}
												class="touch-target rounded-lg bg-danger px-3 text-xs font-semibold text-white"
											>
												Confirmar descarte
											</button>
											<button
												type="button"
												onclick={() => (confirmDiscardDraftId = null)}
												class="touch-target rounded-lg border border-border bg-canvas px-2.5 text-xs text-ink"
											>
												Cancelar
											</button>
										{:else}
											<button
												type="button"
												onclick={() => (confirmDiscardDraftId = draft.id)}
												class="touch-target inline-flex items-center gap-1 rounded-lg border border-border px-3 text-xs text-danger hover:bg-danger-soft"
											>
												<Trash2 class="h-3.5 w-3.5" aria-hidden="true" />
												<span>Descartar</span>
											</button>
										{/if}
									</div>
								</div>
							</article>
						{/each}
					</div>
				</section>
			{/if}

			<!-- Relevamientos en servidor -->
			<section class="space-y-3">
				<div class="flex flex-wrap items-center justify-between gap-2">
					<h2 class="text-sm font-semibold tracking-wide text-ink-muted uppercase">
						Registros del proyecto en servidor
					</h2>
					<div class="flex flex-wrap items-center gap-1.5">
						{#if session.isAdmin && (submissions.length > 0 || localDrafts.length > 0)}
							<button
								type="button"
								onclick={() => {
									purgeConfirmText = '';
									purgeModalOpen = true;
								}}
								class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-danger-border bg-danger-soft px-3 text-xs font-semibold text-danger hover:bg-danger hover:text-white"
							>
								<Trash2 class="h-3.5 w-3.5" aria-hidden="true" />
								<span>Vaciar respuestas</span>
							</button>
						{/if}
						{#each [
							{ val: '', label: 'Todos' },
							{ val: 'draft', label: 'Borradores' },
							{ val: 'finalized', label: 'Finalizados' },
							{ val: 'reviewed', label: 'Revisados' }
						] as tab (tab.label)}
							<button
								type="button"
								onclick={() => {
									statusFilter = tab.val as SubmissionStatus | '';
									if (session.activeProjectId) refreshSubmissions(session.activeProjectId);
								}}
								class="touch-target rounded-lg border px-3 text-xs font-medium {statusFilter === tab.val
									? 'border-brand bg-brand-soft text-brand'
									: 'border-border bg-surface text-ink-muted'}"
							>
								{tab.label}
							</button>
						{/each}
					</div>
				</div>

				{#if loading}
					<div class="rounded-xl border border-border bg-surface p-6 text-sm text-ink-muted">
						Cargando relevamientos…
					</div>
				{:else if submissions.length === 0}
					<div class="rounded-xl border border-dashed border-border bg-surface p-6 text-center text-sm text-ink-muted">
						No hay registros en el servidor para este filtro.
					</div>
				{:else}
					<div class="grid gap-3">
						{#each submissions as sub (sub.id)}
							<article class="rounded-xl border border-border bg-surface p-4 shadow-xs">
								<div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
									<div class="min-w-0">
										<div class="flex flex-wrap items-center gap-2">
											<span class="text-sm font-semibold text-ink">
												{submissionDisplayName(sub.code, sub.label)}
											</span>
											<span
												class="inline-flex rounded-full border px-2.5 py-0.5 text-xs font-medium {submissionBadgeClass(
													sub.status
												)}"
											>
												{submissionStatusLabel(sub.status)}
											</span>
										</div>
										<p class="mt-1 text-xs text-ink-muted">
											{#if sub.form_title}
												{sub.form_title} · v{sub.version_number}
											{:else}
												Solo mapa
											{/if}
											· {sub.facilitator_name} ·
											{sub.participation_mode === 'voluntary' ? 'Con datos voluntarios' : 'Anónima'} ·
											{sub.feature_count} {sub.feature_count === 1 ? 'punto' : 'puntos'} · {formatDate(sub.updated_at)}
										</p>
									</div>

									<div class="flex flex-wrap gap-2">
										{#if session.activeProject.config?.participation_mode !== 'survey_only'}
											<a
												href="/mapa?submission={encodeURIComponent(sub.id)}"
												class="touch-target inline-flex items-center justify-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-semibold text-ink hover:bg-surface-subtle"
											>
												<MapPin class="h-3.5 w-3.5 text-brand" aria-hidden="true" />
												<span>Mapa ({sub.feature_count})</span>
											</a>
										{/if}
										<a
											href="/encuestas/relevamiento?id={encodeURIComponent(sub.id)}"
											class="touch-target inline-flex items-center justify-center gap-1.5 rounded-lg border border-border bg-canvas px-3.5 text-xs font-semibold text-ink hover:bg-surface-subtle"
										>
											<ClipboardList class="h-3.5 w-3.5" aria-hidden="true" />
											<span>{sub.status === 'draft' ? 'Abrir borrador' : 'Ver detalle'}</span>
										</a>
										{#if session.isAdmin || (sub.status === 'draft' && sub.facilitator_id === session.user?.id)}
											<button
												type="button"
												onclick={() => (deleteTargetSub = sub)}
												aria-label="Eliminar {submissionDisplayName(sub.code, sub.label)}"
												class="touch-target inline-flex items-center justify-center rounded-lg border border-border bg-canvas px-2.5 text-danger hover:bg-danger-soft"
											>
												<Trash2 class="h-3.5 w-3.5" aria-hidden="true" />
											</button>
										{/if}
									</div>
								</div>
							</article>
						{/each}
					</div>
				{/if}
			</section>
		{:else if session.isAdmin}
			<!-- Constructor y versiones (Admin) -->
			<section class="flex flex-wrap gap-2">
				<button
					type="button"
					disabled={busy}
					onclick={() => createForm()}
					class="touch-target inline-flex items-center gap-2 rounded-xl bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
				>
					<Plus class="h-4 w-4" aria-hidden="true" />
					<span>Nuevo formulario</span>
				</button>
			</section>

			{#if forms.length > 0}
				<div class="grid gap-3 sm:grid-cols-2">
					{#each forms as f (f.id)}
						<button
							type="button"
							onclick={() => openFormEditor(f.id)}
							class="rounded-xl border p-4 text-left transition {selectedFormDetail?.form.id === f.id
								? 'border-brand bg-brand-soft/40 ring-1 ring-brand-border'
								: 'border-border bg-surface hover:border-border-strong'}"
						>
							<div class="flex items-start justify-between gap-2">
								<span class="font-semibold text-ink">{f.title}</span>
								<FileText class="h-4 w-4 shrink-0 text-brand" aria-hidden="true" />
							</div>
							<p class="mt-1.5 text-xs text-ink-muted">
								{#if f.published_version}
									Publicada: v{f.published_version.version_number}
								{:else}
									Sin versión publicada
								{/if}
								{#if f.draft_version}
									· Borrador: v{f.draft_version.version_number}
								{/if}
							</p>
						</button>
					{/each}
				</div>
			{/if}

			{#if selectedFormDetail && currentVersion}
				<section class="space-y-4 rounded-xl border border-brand-border bg-surface p-4 shadow-xs sm:p-6">
					<div class="flex flex-wrap items-center justify-between gap-3 border-b border-border pb-4">
						<div class="flex flex-wrap items-center gap-2">
							<Layers class="h-4 w-4 text-brand" aria-hidden="true" />
							<span class="text-sm font-semibold text-ink">Versiones:</span>
							{#each selectedFormDetail.versions as ver (ver.id)}
								<button
									type="button"
									onclick={() => selectVersion(ver)}
									class="touch-target rounded-lg border px-3 text-xs font-medium {ver.id === currentVersion.id
										? 'border-brand bg-brand text-white'
										: 'border-border bg-canvas text-ink'}"
								>
									v{ver.version_number} ({ver.status === 'published' ? 'Publicada' : 'Borrador'})
								</button>
							{/each}
						</div>

						<div class="flex flex-wrap gap-2">
							<button
								type="button"
								onclick={() => (showPreview = !showPreview)}
								class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-ink"
							>
								<Eye class="h-3.5 w-3.5" aria-hidden="true" />
								<span>{showPreview ? 'Editar' : 'Vista previa'}</span>
							</button>

							{#if isDraftEditable}
								<button
									type="button"
									disabled={busy}
									onclick={saveDraftVersion}
									class="touch-target rounded-lg border border-brand bg-brand-soft px-3.5 text-xs font-semibold text-brand hover:bg-brand hover:text-white"
								>
									Guardar borrador
								</button>
								{#if confirmPublish}
									<button
										type="button"
										disabled={busy}
										onclick={publishCurrentVersion}
										class="touch-target rounded-lg bg-brand px-3.5 text-xs font-semibold text-white hover:bg-brand-hover"
									>
										Confirmar publicación inmutable
									</button>
									<button
										type="button"
										onclick={() => (confirmPublish = false)}
										class="touch-target rounded-lg border border-border bg-canvas px-2.5 text-xs text-ink"
									>
										Cancelar
									</button>
								{:else}
									<button
										type="button"
										disabled={busy}
										onclick={() => (confirmPublish = true)}
										class="touch-target rounded-lg bg-brand px-3.5 text-xs font-semibold text-white hover:bg-brand-hover"
									>
										Publicar v{currentVersion.version_number}
									</button>
								{/if}
							{:else if !selectedFormDetail.versions.some((v) => v.status === 'draft')}
								<button
									type="button"
									disabled={busy}
									onclick={() => createNewDraftFromVersion(currentVersion.id)}
									class="touch-target rounded-lg bg-brand px-3.5 text-xs font-semibold text-white hover:bg-brand-hover"
								>
									Crear nueva versión borrador
								</button>
							{/if}
						</div>
					</div>

					{#if !isDraftEditable}
						<div class="flex items-center gap-2 rounded-lg border border-border bg-canvas px-3.5 py-2.5 text-xs text-ink-muted">
							<Lock class="h-4 w-4 shrink-0 text-brand" aria-hidden="true" />
							<span>
								La versión v{currentVersion.version_number} está publicada y es inmutable para preservar la validez histórica de las respuestas.
							</span>
						</div>
					{/if}

					{#if showPreview || !isDraftEditable}
						<div class="space-y-4">
							<div>
								<h3 class="text-lg font-semibold text-ink">{editTitle}</h3>
								{#if editDescription}
									<p class="mt-1 text-sm text-ink-muted">{editDescription}</p>
								{/if}
							</div>
							{#each editSchema.sections as sec, sIdx (sIdx)}
								<div class="rounded-lg border border-border bg-canvas p-4">
									<h4 class="text-sm font-semibold text-ink">
										{sIdx + 1}. {sec.title}
									</h4>
									<ul class="mt-2 space-y-2">
										{#each sec.questions as q (q.id)}
											<li class="rounded-md border border-border bg-surface px-3 py-2 text-xs">
												<div class="flex flex-wrap items-center justify-between gap-2">
													<span class="font-medium text-ink">
														{q.label}
														{#if q.required}<span class="text-danger">*</span>{/if}
													</span>
													<span class="rounded bg-surface-subtle px-1.5 py-0.5 text-[11px] text-ink-muted">
														{q.question_type} · <code>{q.id}</code>
													</span>
												</div>
												{#if q.help_text}
													<p class="mt-1 text-ink-muted">{q.help_text}</p>
												{/if}
											</li>
										{/each}
									</ul>
								</div>
							{/each}
						</div>
					{:else}
						<div class="space-y-4">
							<div class="grid gap-3 sm:grid-cols-2">
								<div class="sm:col-span-2">
									<label for="form-edit-title" class="mb-1 block text-xs font-medium text-ink">
										Título del formulario
									</label>
									<input
										id="form-edit-title"
										type="text"
										bind:value={editTitle}
										class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm text-ink"
									/>
								</div>
								<div class="sm:col-span-2">
									<label for="form-edit-desc" class="mb-1 block text-xs font-medium text-ink">
										Descripción del formulario
									</label>
									<textarea
										id="form-edit-desc"
										rows="2"
										maxlength="2000"
										bind:value={editDescription}
										placeholder="Indicaciones o contexto del formulario…"
										class="w-full rounded-lg border border-border bg-canvas p-3 text-sm text-ink"
									></textarea>
								</div>
							</div>

							{#each editSchema.sections as sec, sIdx (sIdx)}
								<div class="space-y-3 rounded-xl border border-border bg-canvas p-4">
									<div class="flex flex-wrap items-center gap-2">
										<input
											type="text"
											bind:value={sec.title}
											aria-label="Título de sección"
											class="touch-target flex-1 rounded-lg border border-border bg-surface px-3 text-sm font-semibold text-ink"
										/>
										<button
											type="button"
											onclick={() => addQuestion(sIdx)}
											class="touch-target rounded-lg border border-brand bg-brand-soft px-3 text-xs font-semibold text-brand"
										>
											+ Pregunta
										</button>
										<button
											type="button"
											onclick={() => removeSection(sIdx)}
											class="touch-target rounded-lg border border-border bg-surface px-3 text-xs text-danger"
										>
											Quitar sección
										</button>
									</div>

									<div class="space-y-2.5">
										{#each sec.questions as q, qIdx (qIdx)}
											{@const priors = priorQuestions(sIdx, qIdx)}
											{@const condTarget = q.condition ? priors.find((p) => p.id === q.condition?.question_id) : undefined}
											<div class="space-y-2 rounded-lg border border-border bg-surface p-3">
												<div class="grid gap-2 sm:grid-cols-12">
													<input
														type="text"
														bind:value={q.label}
														aria-label="Enunciado de pregunta"
														placeholder="Enunciado"
														class="touch-target rounded-lg border border-border bg-canvas px-3 text-sm text-ink sm:col-span-5"
													/>
													<input
														type="text"
														bind:value={q.id}
														aria-label="ID semántico"
														placeholder="id_semantico"
														class="touch-target rounded-lg border border-border bg-canvas px-3 font-mono text-xs text-ink sm:col-span-3"
													/>
													<select
														value={q.question_type}
														onchange={(e) =>
															handleQuestionTypeChange(
																q,
																(e.currentTarget as HTMLSelectElement).value as QuestionType
															)}
														class="touch-target rounded-lg border border-border bg-canvas px-2 text-xs text-ink sm:col-span-2"
													>
														<option value="single_choice">Única</option>
														<option value="multi_choice">Múltiple</option>
														<option value="boolean">Sí / No</option>
														<option value="short_text">Texto corto</option>
														<option value="long_text">Texto largo</option>
														<option value="number">Número</option>
														<option value="scale">Escala</option>
														<option value="select">Lista</option>
														<option value="file">Fotografía / adjunto</option>
													</select>
													<div class="flex items-center justify-between gap-2 sm:col-span-2">
														<label class="flex items-center gap-1.5 text-xs text-ink">
															<input type="checkbox" bind:checked={q.required} />
															<span>Oblig.</span>
														</label>
														<button
															type="button"
															onclick={() => removeQuestion(sIdx, qIdx)}
															aria-label="Quitar pregunta"
															class="rounded p-1.5 text-danger hover:bg-danger-soft"
														>
															<Trash2 class="h-4 w-4" aria-hidden="true" />
														</button>
													</div>
												</div>

												<input
													type="text"
													value={q.help_text ?? ''}
													oninput={(e) => {
														const v = (e.currentTarget as HTMLInputElement).value;
														q.help_text = v.trim() ? v : null;
													}}
													placeholder="Texto de ayuda opcional (instrucción breve para el facilitador)"
													class="w-full rounded-lg border border-border bg-canvas px-3 py-1.5 text-xs text-ink"
												/>

												{#if q.question_type === 'scale'}
													<div class="grid gap-2 border-t border-border pt-2 sm:grid-cols-4">
														<label class="text-xs text-ink-muted">
															Mínimo
															<input
																type="number"
																bind:value={q.scale_min}
																class="mt-0.5 w-full rounded border border-border bg-canvas px-2 py-1 text-xs text-ink"
															/>
														</label>
														<label class="text-xs text-ink-muted">
															Máximo
															<input
																type="number"
																bind:value={q.scale_max}
																class="mt-0.5 w-full rounded border border-border bg-canvas px-2 py-1 text-xs text-ink"
															/>
														</label>
														<label class="text-xs text-ink-muted">
															Etiqueta mín.
															<input
																type="text"
																bind:value={q.scale_min_label}
																class="mt-0.5 w-full rounded border border-border bg-canvas px-2 py-1 text-xs text-ink"
															/>
														</label>
														<label class="text-xs text-ink-muted">
															Etiqueta máx.
															<input
																type="text"
																bind:value={q.scale_max_label}
																class="mt-0.5 w-full rounded border border-border bg-canvas px-2 py-1 text-xs text-ink"
															/>
														</label>
													</div>
												{/if}

												{#if priors.length > 0}
													<div class="flex flex-wrap items-center gap-2 border-t border-border pt-2 text-xs">
														<span class="font-medium text-ink-muted">Mostrar si:</span>
														<select
															value={q.condition?.question_id ?? ''}
															onchange={(e) =>
																setConditionTarget(
																	q,
																	(e.currentTarget as HTMLSelectElement).value,
																	priors
																)}
															class="rounded border border-border bg-canvas px-2 py-1 text-xs text-ink"
														>
															<option value="">Siempre visible</option>
															{#each priors as p (p.id)}
																<option value={p.id}>{p.label} ({p.id})</option>
															{/each}
														</select>
														{#if q.condition}
															<select
																bind:value={q.condition.operator}
																class="rounded border border-border bg-canvas px-2 py-1 text-xs text-ink"
															>
																<option value="eq">es igual a</option>
																<option value="ne">es distinto de</option>
																<option value="includes">incluye</option>
															</select>
															{#if condTarget?.question_type === 'boolean'}
																<select
																	value={q.condition.value === true ? 'true' : 'false'}
																	onchange={(e) => {
																		if (q.condition) {
																			q.condition.value =
																				(e.currentTarget as HTMLSelectElement).value === 'true';
																		}
																	}}
																	class="rounded border border-border bg-canvas px-2 py-1 text-xs text-ink"
																>
																	<option value="true">Sí</option>
																	<option value="false">No</option>
																</select>
															{:else if condTarget?.options && condTarget.options.length > 0}
																<select
																	value={String(q.condition.value ?? '')}
																	onchange={(e) => {
																		if (q.condition) {
																			q.condition.value = (e.currentTarget as HTMLSelectElement).value;
																		}
																	}}
																	class="rounded border border-border bg-canvas px-2 py-1 text-xs text-ink"
																>
																	{#each condTarget.options as opt (opt.id)}
																		<option value={opt.id}>{opt.label}</option>
																	{/each}
																</select>
															{:else}
																<input
																	type="text"
																	value={String(q.condition.value ?? '')}
																	oninput={(e) => {
																		if (q.condition) {
																			q.condition.value = (e.currentTarget as HTMLInputElement).value;
																		}
																	}}
																	placeholder="Valor"
																	class="rounded border border-border bg-canvas px-2 py-1 text-xs text-ink"
																/>
															{/if}
														{/if}
													</div>
												{/if}

												{#if ['single_choice', 'multi_choice', 'select'].includes(q.question_type)}
													<div class="space-y-1.5 border-t border-border pt-2">
														<div class="flex flex-wrap items-center justify-between gap-2">
															<span class="text-xs font-medium text-ink-muted">Opciones:</span>
															<div class="flex items-center gap-3">
																<label class="flex items-center gap-1 text-xs text-ink-muted">
																	<input type="checkbox" bind:checked={q.allow_other} />
																	<span>Incluir «Otros»</span>
																</label>
																<button
																	type="button"
																	onclick={() => addOption(q)}
																	class="rounded border border-border px-2 py-1 text-xs text-brand"
																>
																	+ Opción
																</button>
															</div>
														</div>
														<div class="grid gap-1.5 sm:grid-cols-2">
															{#each q.options ?? [] as o, oIdx (o.id + oIdx)}
																<div class="flex gap-1.5">
																	<input
																		type="text"
																		bind:value={o.label}
																		class="w-full rounded border border-border bg-canvas px-2 py-1 text-xs"
																	/>
																	<button
																		type="button"
																		onclick={() =>
																			(q.options = (q.options ?? []).filter((_, i) => i !== oIdx))}
																		class="rounded px-2 text-xs text-danger hover:bg-danger-soft"
																	>
																		×
																	</button>
																</div>
															{/each}
														</div>
													</div>
												{/if}
											</div>
										{/each}
									</div>
								</div>
							{/each}

							<button
								type="button"
								onclick={addSection}
								class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-dashed border-brand px-4 text-xs font-semibold text-brand"
							>
								<Plus class="h-4 w-4" aria-hidden="true" />
								<span>Añadir sección</span>
							</button>
						</div>
					{/if}
				</section>
			{/if}
		{/if}
	</div>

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
		publishedFormVersionId={selectedFormIdForNew || null}
		participationMode={session.activeProject.config?.participation_mode ?? 'both'}
	/>

	<ModalDialog
		open={deleteTargetSub !== null}
		title="¿Eliminar relevamiento?"
		subtitle={deleteTargetSub ? submissionDisplayName(deleteTargetSub.code, deleteTargetSub.label) : undefined}
		size="sm"
		onclose={() => (deleteTargetSub = null)}
	>
		{#if deleteTargetSub}
			<div class="space-y-4 text-sm text-ink-muted">
				<p>
					Se borrarán sus respuestas, {deleteTargetSub.feature_count}{' '}
					{deleteTargetSub.feature_count === 1 ? 'punto' : 'puntos'} en el mapa y las fotografías asociadas. Esta acción no se puede deshacer.
				</p>
				<div class="flex justify-end gap-2">
					<button
						type="button"
						onclick={() => (deleteTargetSub = null)}
						class="touch-target rounded-xl border border-border bg-canvas px-4 text-xs font-semibold text-ink"
					>
						Conservar
					</button>
					<button
						type="button"
						disabled={busy}
						onclick={handleDeleteSubmission}
						class="touch-target rounded-xl bg-danger px-4 text-xs font-semibold text-white hover:bg-danger-hover disabled:opacity-60"
					>
						{busy ? 'Eliminando…' : 'Eliminar relevamiento'}
					</button>
				</div>
			</div>
		{/if}
	</ModalDialog>

	{#if session.isAdmin}
		<ModalDialog
			bind:open={purgeModalOpen}
			title="Vaciar todas las respuestas"
			subtitle={session.activeProject.name}
			size="sm"
		>
			<form onsubmit={handlePurgeSubmissions} class="space-y-4 text-sm">
				<div class="rounded-xl border border-danger-border bg-danger-soft p-3 text-xs text-danger">
					Se eliminarán <strong>todos los relevamientos, puntos del mapa y fotos</strong> de este proyecto. Tu formulario y categorías del mapa permanecerán intactos.
				</div>
				<div>
					<label for="purge-confirm-input" class="mb-1.5 block text-xs font-semibold text-ink">
						Escribe <strong>BORRAR</strong> para confirmar:
					</label>
					<input
						id="purge-confirm-input"
						type="text"
						bind:value={purgeConfirmText}
						autocomplete="off"
						placeholder="BORRAR"
						class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink"
					/>
				</div>
				<div class="flex justify-end gap-2">
					<button
						type="button"
						onclick={() => (purgeModalOpen = false)}
						class="touch-target rounded-xl border border-border bg-canvas px-4 text-xs font-semibold text-ink"
					>
						Cancelar
					</button>
					<button
						type="submit"
						disabled={busy || purgeConfirmText.trim().toUpperCase() !== 'BORRAR'}
						class="touch-target rounded-xl bg-danger px-4 text-xs font-semibold text-white hover:bg-danger-hover disabled:opacity-45"
					>
						{busy ? 'Vaciando…' : 'Vaciar todas las respuestas'}
					</button>
				</div>
			</form>
		</ModalDialog>
	{/if}
{/if}
