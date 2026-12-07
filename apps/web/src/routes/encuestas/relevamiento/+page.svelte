<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import {
		ArrowLeft,
		ArrowRight,
		CheckCircle2,
		AlertCircle,
		Cloud,
		CloudOff,
		RefreshCw,
		ShieldCheck,
		Pencil,
		MapPin,
		Trash2,
		ExternalLink
	} from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';
	import ModalDialog from '$lib/components/ModalDialog.svelte';
	import { prepareImageForUpload } from '$lib/image-upload';
	import { submissionDisplayName } from '$lib/format';
	import {
		deleteLocalDraft,
		getLocalDraft,
		markDraftSynced,
		saveLocalDraft,
		syncStateLabel,
		type DraftSyncState
	} from '$lib/drafts';
	import { findMissingRequired, isQuestionVisible } from '$lib/form-eval';
	import type {
		FormQuestion,
		FormSchema,
		GeoFeature,
		SubmissionParticipationMode,
		SubmissionStatus,
		VoluntaryData
	} from '$lib/types';

	let submissionId = $derived(page.url.searchParams.get('id') ?? '');
	let initialFvId = $derived(page.url.searchParams.get('fv') ?? '');
	let isNewParam = $derived(page.url.searchParams.get('new') === '1');

	let loading = $state(true);
	let busy = $state(false);
	let errorMessage = $state('');
	let successMessage = $state('');

	let formId = $state('');
	let formTitle = $state('');
	let formVersionId = $state('');
	let versionNumber = $state(1);
	let schema = $state<FormSchema>({ sections: [] });
	let submissionCode = $state('');
	let submissionLabel = $state('');
	let featureCount = $state(0);
	let editingLabel = $state(false);
	let labelDraft = $state('');

	let status = $state<SubmissionStatus>('draft');
	let serverRevision = $state<number | null>(null);
	let syncState = $state<DraftSyncState>('local');
	let conflictServerRevision = $state<number | null>(null);

	let participationMode = $state<SubmissionParticipationMode>('anonymous');
	let voluntaryData = $state<VoluntaryData>({});
	let voluntaryDirty = $state(false);
	let answers = $state<Record<string, unknown>>({});

	let currentStep = $state(0); // 0..sections.length-1, sections.length = resumen
	let confirmAnonymousSwitch = $state(false);

	// Admin edit & media viewer state
	let adminEditOpen = $state(false);
	let adminEditSnapshot = $state<Record<string, unknown> | null>(null);
	let adminReason = $state('');
	let adminTargetStatus = $state<'reviewed' | 'finalized' | 'archived'>('reviewed');
	let linkedFeatures = $state<GeoFeature[]>([]);
	let lightboxPhoto = $state<{ url: string; label: string } | null>(null);
	let confirmDeleteOpen = $state(false);

	let syncTimer: ReturnType<typeof setTimeout> | null = null;
	let editVersion = 0;
	let activeSyncPromise: Promise<boolean> | null = null;
	let syncQueued = false;

	onMount(() => {
		initSubmission();

		const handleOnlineOrFocus = () => {
			if (status === 'draft' && (syncState === 'pending' || syncState === 'error' || syncState === 'local')) {
				syncDraftToServer();
			}
		};
		const handleBeforeUnload = (e: BeforeUnloadEvent) => {
			if (status === 'draft' && syncState !== 'synced') {
				e.preventDefault();
			}
		};

		window.addEventListener('online', handleOnlineOrFocus);
		document.addEventListener('visibilitychange', handleOnlineOrFocus);
		window.addEventListener('beforeunload', handleBeforeUnload);

		return () => {
			if (syncTimer) clearTimeout(syncTimer);
			window.removeEventListener('online', handleOnlineOrFocus);
			document.removeEventListener('visibilitychange', handleOnlineOrFocus);
			window.removeEventListener('beforeunload', handleBeforeUnload);
		};
	});

	async function initSubmission() {
		const pid = session.activeProjectId;
		const uid = session.user?.id;
		if (!pid || !uid || !submissionId) {
			errorMessage = 'Faltan datos de proyecto o identificador de relevamiento.';
			loading = false;
			return;
		}

		loading = true;
		errorMessage = '';

		let local: Awaited<ReturnType<typeof getLocalDraft>> = null;
		try {
			local = await getLocalDraft(submissionId, uid);
			if (local && local.syncState !== 'synced') {
				formId = local.formId;
				formTitle = local.formTitle;
				formVersionId = local.formVersionId;
				versionNumber = local.versionNumber;
				schema = local.schema;
				submissionCode = local.code ?? '';
				submissionLabel = local.label ?? '';
				labelDraft = local.label ?? '';
				participationMode = local.participationMode;
				voluntaryData = { ...local.voluntaryData };
				voluntaryDirty = false;
				answers = { ...local.answers };
				serverRevision = local.serverRevision;
				syncState = local.syncState;
				conflictServerRevision = local.conflictRevision;
				session.setActiveSubmission(submissionId);
				loading = false;
				return;
			}

			if (isNewParam && initialFvId && !local) {
				const formsRes = await api.forms.list(pid);
				const matchForm = formsRes.forms.find((f) => f.published_version?.id === initialFvId);
				if (!matchForm) {
					errorMessage = 'No se encontró la versión publicada seleccionada.';
					loading = false;
					return;
				}
				const detail = await api.forms.get(pid, matchForm.id);
				const ver = detail.versions.find((v) => v.id === initialFvId);
				if (!ver) {
					errorMessage = 'No se encontró la definición del formulario.';
					loading = false;
					return;
				}
				formId = detail.form.id;
				formTitle = detail.form.title;
				formVersionId = ver.id;
				versionNumber = ver.version_number;
				schema = ver.schema_json;
				participationMode =
					session.activeProject?.config?.allow_anonymous === false ? 'voluntary' : 'anonymous';
				voluntaryDirty = false;
				status = 'draft';
				syncState = 'local';
				session.setActiveSubmission(submissionId);
				await persistLocally('local');
				loading = false;
				return;
			}

			const [remote, featRes] = await Promise.all([
				api.submissions.get(pid, submissionId),
				api.features.list(pid, { submission_id: submissionId, limit: 200 }).catch(() => null)
			]);
			linkedFeatures = featRes?.features ?? [];
			submissionCode = remote.submission.code;
			submissionLabel = remote.submission.label;
			labelDraft = remote.submission.label;
			featureCount = remote.feature_count;
			status = remote.submission.status;
			serverRevision = remote.submission.revision;
			participationMode = remote.submission.participation_mode;
			voluntaryData = remote.voluntary_data ? { ...remote.voluntary_data } : {};
			voluntaryDirty = false;
			if (status === 'draft') {
				session.setActiveSubmission(submissionId);
			}

			if (!remote.form_version || !remote.survey_response) {
				const formsRes = await api.forms.list(pid);
				const firstPublished = formsRes.forms.find((f) => f.published_version !== null);
				if (firstPublished?.published_version && session.activeProject?.config?.participation_mode !== 'map_only') {
					const detail = await api.forms.get(pid, firstPublished.id);
					const ver = detail.versions.find((v) => v.id === firstPublished.published_version?.id);
					if (ver) {
						formId = detail.form.id;
						formTitle = detail.form.title;
						formVersionId = ver.id;
						versionNumber = ver.version_number;
						schema = ver.schema_json;
						answers = {};
						syncState = 'synced';
						if (status === 'finalized' || status === 'reviewed') {
							currentStep = schema.sections.length;
						}
						return;
					}
				}
				formId = '';
				formTitle = 'Relevamiento en mapa';
				formVersionId = '';
				versionNumber = 1;
				schema = { sections: [] };
				answers = {};
				syncState = 'synced';
				currentStep = 0;
				return;
			}

			formId = remote.form_version.form_id;
			formTitle = remote.form_version.form_title;
			formVersionId = remote.form_version.id;
			versionNumber = remote.form_version.version_number;
			schema = remote.form_version.schema_json;
			answers = { ...remote.survey_response.answers };
			syncState = 'synced';
			if (status === 'finalized' || status === 'reviewed') {
				currentStep = schema.sections.length;
			}
		} catch (err) {
			if (local) {
				formId = local.formId;
				formTitle = local.formTitle;
				formVersionId = local.formVersionId;
				versionNumber = local.versionNumber;
				schema = local.schema;
				submissionCode = local.code ?? '';
				submissionLabel = local.label ?? '';
				labelDraft = local.label ?? '';
				participationMode = local.participationMode;
				voluntaryData = { ...local.voluntaryData };
				voluntaryDirty = false;
				answers = { ...local.answers };
				serverRevision = local.serverRevision;
				syncState = 'error';
				session.setActiveSubmission(submissionId);
				errorMessage = 'Sin conexión con el servidor; trabajando sobre la última copia local.';
			} else {
				errorMessage =
					err instanceof ApiClientError ? err.message : 'No se pudo cargar el relevamiento.';
			}
		} finally {
			loading = false;
		}
	}

	async function persistLocally(nextState: DraftSyncState, errText: string | null = null) {
		if (!session.user || !session.activeProjectId || status !== 'draft') return;
		syncState = nextState;
		await saveLocalDraft({
			id: submissionId,
			userId: session.user.id,
			projectId: session.activeProjectId,
			code: submissionCode || undefined,
			label: submissionLabel || undefined,
			formId,
			formTitle,
			formVersionId,
			versionNumber,
			schema,
			participationMode,
			voluntaryData,
			answers,
			serverRevision,
			syncState: nextState,
			lastError: errText,
			conflictRevision: conflictServerRevision,
			updatedAt: new Date().toISOString()
		});
	}

	function scheduleSync() {
		if (status !== 'draft') return;
		editVersion += 1;
		persistLocally('pending');
		if (syncTimer) clearTimeout(syncTimer);
		syncTimer = setTimeout(() => {
			syncTimer = null;
			void syncDraftToServer();
		}, 1200);
	}

	async function syncDraftToServer(): Promise<boolean> {
		if (!session.activeProjectId || status !== 'draft' || !formVersionId) return false;
		if (activeSyncPromise) {
			syncQueued = true;
			return activeSyncPromise;
		}

		const run = async (): Promise<boolean> => {
			const sentEditVersion = editVersion;
			const pid = session.activeProjectId;
			if (!pid) return false;
			try {
				const sentVoluntary = participationMode === 'anonymous' || voluntaryDirty;
				const res = await api.submissions.upsert(pid, submissionId, {
					form_version_id: formVersionId,
					participation_mode: participationMode,
					started: true,
					answers,
					...(sentVoluntary
						? { voluntary_data: participationMode === 'voluntary' ? voluntaryData : null }
						: {}),
					expected_revision: serverRevision ?? undefined
				});
				if (sentVoluntary) voluntaryDirty = false;
				serverRevision = res.submission.revision;
				submissionCode = res.submission.code;
				submissionLabel = res.submission.label;
				featureCount = res.feature_count;
				conflictServerRevision = null;
				if (isNewParam) {
					await goto(`/encuestas/relevamiento?id=${encodeURIComponent(submissionId)}`, {
						replaceState: true,
						noScroll: true
					});
				}
				if (editVersion === sentEditVersion) {
					syncState = 'synced';
					await markDraftSynced(submissionId, res.submission.revision, true);
				} else {
					syncState = 'pending';
					syncQueued = true;
				}
				return true;
			} catch (err) {
				if (err instanceof ApiClientError && err.status === 409) {
					const srvRev =
						typeof err.details?.current_revision === 'number'
							? err.details.current_revision
							: null;
					conflictServerRevision = srvRev;
					await persistLocally('conflict', err.message);
				} else {
					const msg = err instanceof ApiClientError ? err.message : 'Sin conexión';
					await persistLocally('error', msg);
				}
				return false;
			} finally {
				activeSyncPromise = null;
				if (syncQueued && status === 'draft') {
					syncQueued = false;
					void syncDraftToServer();
				}
			}
		};

		activeSyncPromise = run();
		return activeSyncPromise;
	}

	async function resolveConflictOverwrite() {
		if (conflictServerRevision === null) return;
		serverRevision = conflictServerRevision;
		conflictServerRevision = null;
		await syncDraftToServer();
	}

	async function resolveConflictReloadServer() {
		if (!session.activeProjectId) return;
		await deleteLocalDraft(submissionId);
		await initSubmission();
	}

	function setParticipationMode(next: SubmissionParticipationMode) {
		if (next === participationMode) return;
		const hasVoluntary =
			Boolean(voluntaryData.nombre_o_alias?.trim()) ||
			Boolean(voluntaryData.contacto?.trim()) ||
			Boolean(voluntaryData.referencia_barrial?.trim());
		if (next === 'anonymous' && hasVoluntary && !confirmAnonymousSwitch) {
			confirmAnonymousSwitch = true;
			return;
		}
		confirmAnonymousSwitch = false;
		participationMode = next;
		voluntaryDirty = true;
		if (next === 'anonymous') {
			voluntaryData = {};
		}
		scheduleSync();
	}

	function toggleMultiOption(qId: string, optId: string) {
		const prev = Array.isArray(answers[qId]) ? [...(answers[qId] as string[])] : [];
		const idx = prev.indexOf(optId);
		if (idx >= 0) {
			prev.splice(idx, 1);
		} else {
			prev.push(optId);
		}
		answers = { ...answers, [qId]: prev };
		scheduleSync();
	}

	function setAnswer(qId: string, val: unknown) {
		answers = { ...answers, [qId]: val };
		scheduleSync();
	}

	const missingRequired = $derived(findMissingRequired(schema, answers));
	const surveyHasAnswers = $derived(
		Object.entries(answers).some(
			([k, v]) =>
				!k.endsWith('__other') &&
				v !== null &&
				v !== undefined &&
				v !== '' &&
				!(Array.isArray(v) && v.length === 0)
		)
	);
	const mustValidateSurvey = $derived(featureCount === 0 || surveyHasAnswers);
	const isSummaryStep = $derived(currentStep >= schema.sections.length);
	const currentSection = $derived(schema.sections[currentStep] ?? null);

	async function saveSubmissionLabel(event: SubmitEvent) {
		event.preventDefault();
		if (!session.activeProjectId) return;
		busy = true;
		errorMessage = '';
		try {
			const res = await api.submissions.updateMeta(session.activeProjectId, submissionId, {
				label: labelDraft.trim()
			});
			submissionLabel = res.submission.label;
			labelDraft = res.submission.label;
			editingLabel = false;
			successMessage = 'Nombre del relevamiento actualizado.';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo actualizar el nombre.';
		} finally {
			busy = false;
		}
	}

	async function handleFinalize() {
		if (!session.activeProjectId) return;
		errorMessage = '';
		successMessage = '';
		if (mustValidateSurvey && missingRequired.length > 0) {
			errorMessage = `Faltan ${missingRequired.length} pregunta(s) obligatoria(s) por completar.`;
			return;
		}
		busy = true;
		try {
			if (syncTimer) {
				clearTimeout(syncTimer);
				syncTimer = null;
			}
			if (activeSyncPromise) {
				await activeSyncPromise;
			}
			if (syncState !== 'synced' || serverRevision === null) {
				if (formVersionId && (surveyHasAnswers || featureCount === 0)) {
					const ok = await syncDraftToServer();
					if (!ok || serverRevision === null) {
						errorMessage = 'No se pudo sincronizar el borrador antes de finalizar.';
						return;
					}
				} else {
					const latest = await api.submissions.get(session.activeProjectId, submissionId);
					serverRevision = latest.submission.revision;
				}
			}
			const res = await api.submissions.finalize(
				session.activeProjectId,
				submissionId,
				serverRevision
			);
			await deleteLocalDraft(submissionId);
			if (session.activeSubmissionId === submissionId) {
				session.setActiveSubmission(null);
			}
			status = res.submission.status;
			serverRevision = res.submission.revision;
			syncState = 'synced';
			await goto(`/encuestas/relevamiento?id=${encodeURIComponent(submissionId)}`, {
				replaceState: true,
				noScroll: true
			});
			successMessage = 'Relevamiento finalizado y guardado en el servidor.';
		} catch (err) {
			errorMessage =
				err instanceof ApiClientError ? err.message : 'No se pudo finalizar el relevamiento.';
		} finally {
			busy = false;
		}
	}

	async function handleAdminEdit(event: SubmitEvent) {
		event.preventDefault();
		if (!session.activeProjectId) return;
		errorMessage = '';
		successMessage = '';
		busy = true;
		try {
			const res = await api.submissions.adminEdit(session.activeProjectId, submissionId, {
				answers,
				reason: adminReason,
				status: adminTargetStatus,
				expected_revision: serverRevision ?? undefined
			});
			status = res.submission.status;
			serverRevision = res.submission.revision;
			answers = { ...(res.survey_response?.answers ?? {}) };
			adminEditSnapshot = null;
			adminEditOpen = false;
			adminReason = '';
			successMessage = 'Corrección administrativa guardada y registrada en auditoría.';
		} catch (err) {
			errorMessage =
				err instanceof ApiClientError ? err.message : 'No se pudo guardar la corrección.';
		} finally {
			busy = false;
		}
	}

	async function handleSurveyFileUpload(qId: string, event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		const pid = session.activeProjectId;
		if (!file || !pid) return;
		busy = true;
		errorMessage = '';
		try {
			if (serverRevision === null || syncState !== 'synced') {
				const ok = await syncDraftToServer();
				if (!ok) {
					errorMessage = 'Sincroniza el borrador antes de subir adjuntos.';
					return;
				}
			}
			const prepared = await prepareImageForUpload(file);
			const uploaded = await api.files.uploadResponseFile(pid, submissionId, qId, prepared);
			const prev = Array.isArray(answers[qId]) ? [...(answers[qId] as string[])] : [];
			setAnswer(qId, [...prev, uploaded.id]);
			successMessage = 'Archivo adjuntado al relevamiento.';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo subir el archivo.';
		} finally {
			busy = false;
		}
	}

	async function handleRemoveSurveyFile(qId: string, fileId: string) {
		const pid = session.activeProjectId;
		if (!pid || busy) return;
		busy = true;
		errorMessage = '';
		try {
			await api.files.remove(pid, fileId);
			const prev = Array.isArray(answers[qId]) ? (answers[qId] as string[]) : [];
			setAnswer(
				qId,
				prev.filter((id) => id !== fileId)
			);
			successMessage = 'Adjunto eliminado.';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo eliminar el adjunto.';
		} finally {
			busy = false;
		}
	}

	async function handleDeleteSubmission() {
		const pid = session.activeProjectId;
		if (!pid || busy) return;
		busy = true;
		errorMessage = '';
		try {
			await api.submissions.remove(pid, submissionId);
			await deleteLocalDraft(submissionId);
			if (session.activeSubmissionId === submissionId) {
				session.setActiveSubmission(null);
			}
			confirmDeleteOpen = false;
			await goto('/encuestas', { replaceState: true });
		} catch (err) {
			errorMessage =
				err instanceof ApiClientError ? err.message : 'No se pudo eliminar el relevamiento.';
		} finally {
			busy = false;
		}
	}

	function isReadOnly(q: FormQuestion): boolean {
		void q;
		return status !== 'draft' && !adminEditOpen;
	}

	function formatAnswer(q: FormQuestion, ans: Record<string, unknown>): string {
		const val = ans[q.id];
		if (val === undefined || val === null || val === '') return '—';
		const otherText = typeof ans[`${q.id}__other`] === 'string' ? (ans[`${q.id}__other`] as string).trim() : '';
		const optLabel = (id: string) =>
			id === '__other__'
				? otherText
					? `Otros: ${otherText}`
					: 'Otros'
				: (q.options?.find((o) => o.id === id)?.label ?? id);

		switch (q.question_type) {
			case 'boolean':
				return val === true ? 'Sí' : val === false ? 'No' : '—';
			case 'single_choice':
			case 'select':
				return typeof val === 'string' ? optLabel(val) : '—';
			case 'multi_choice':
				return Array.isArray(val) && val.length > 0
					? val.map((item) => optLabel(String(item))).join(', ')
					: '—';
			case 'scale':
				return `${val} / ${q.scale_max ?? 5}`;
			case 'file':
				return Array.isArray(val) && val.length > 0 ? `${val.length} adjunto(s)` : '—';
			default:
				return String(val);
		}
	}
</script>

<svelte:head>
	<title>Relevamiento · Territorio</title>
</svelte:head>

{#if loading}
	<div class="rounded-xl border border-border bg-surface p-6 text-sm text-ink-muted">
		Cargando encuesta…
	</div>
{:else}
	<div class="space-y-5">
		<div class="flex flex-wrap items-center justify-between gap-3">
			<div class="flex flex-wrap items-center gap-2">
				<button
					type="button"
					onclick={() => goto('/encuestas')}
					class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 text-xs font-medium text-ink hover:bg-surface-subtle"
				>
					<ArrowLeft class="h-4 w-4" aria-hidden="true" />
					<span>Volver a encuestas</span>
				</button>

				{#if session.activeProject?.config?.participation_mode !== 'survey_only'}
					<a
						href="/mapa?submission={encodeURIComponent(submissionId)}"
						class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-brand bg-brand-soft px-3 text-xs font-semibold text-brand"
					>
						<MapPin class="h-3.5 w-3.5" aria-hidden="true" />
						<span>{status === 'draft' ? `Mapa (${featureCount} pts)` : `Ver puntos (${featureCount})`}</span>
					</a>
				{/if}
			</div>

			{#if status === 'draft'}
				<div class="flex items-center gap-2">
					<span class="inline-flex items-center gap-1.5 rounded-full border border-border bg-surface px-3 py-1 text-xs font-medium text-ink-muted">
						{#if syncState === 'synced'}
							<Cloud class="h-3.5 w-3.5 text-brand" aria-hidden="true" />
						{:else}
							<CloudOff class="h-3.5 w-3.5 text-accent" aria-hidden="true" />
						{/if}
						<span>
							{syncStateLabel(syncState)}
							{#if serverRevision !== null}· rev {serverRevision}{/if}
						</span>
					</span>
					<button
						type="button"
						onclick={() => syncDraftToServer()}
						aria-label="Sincronizar ahora"
						class="touch-target inline-flex items-center justify-center rounded-lg border border-border bg-surface px-2.5 text-ink hover:bg-surface-subtle"
					>
						<RefreshCw class="h-4 w-4" aria-hidden="true" />
					</button>
				</div>
			{:else}
				<div class="flex items-center gap-2">
					<span class="inline-flex items-center gap-1.5 rounded-full bg-brand-soft px-3 py-1 text-xs font-semibold text-brand">
						<ShieldCheck class="h-3.5 w-3.5" aria-hidden="true" />
						<span>Estado: {status} · rev {serverRevision}</span>
					</span>
					{#if session.isAdmin}
						<button
							type="button"
							onclick={() => (confirmDeleteOpen = true)}
							aria-label="Eliminar relevamiento"
							class="touch-target inline-flex items-center justify-center rounded-lg border border-border bg-surface px-2.5 text-danger hover:bg-danger-soft"
						>
							<Trash2 class="h-4 w-4" aria-hidden="true" />
						</button>
					{/if}
				</div>
			{/if}
		</div>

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
				class="flex items-start gap-2.5 rounded-lg border border-brand-border bg-brand-soft px-4 py-3 text-sm text-brand"
			>
				<CheckCircle2 class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
				<span>{successMessage}</span>
			</div>
		{/if}

		{#if syncState === 'conflict'}
			<div role="alert" class="rounded-xl border border-danger-border bg-danger-soft p-4 text-sm text-danger">
				<p class="font-semibold">Conflicto de revisión (409)</p>
				<p class="mt-1 text-xs">
					El servidor tiene la revisión {conflictServerRevision ?? 'más reciente'}. Tu borrador local sigue intacto en este dispositivo.
				</p>
				<div class="mt-3 flex flex-wrap gap-2">
					<button
						type="button"
						onclick={resolveConflictReloadServer}
						class="touch-target rounded-lg border border-danger-border bg-surface px-3 text-xs font-semibold text-danger"
					>
						Cargar del servidor
					</button>
					<button
						type="button"
						onclick={resolveConflictOverwrite}
						class="touch-target rounded-lg bg-danger px-3 text-xs font-semibold text-white"
					>
						Sobrescribir con mis cambios
					</button>
				</div>
			</div>
		{/if}

		<header class="rounded-xl border border-border bg-surface p-4 sm:p-5">
			<div class="flex flex-wrap items-center justify-between gap-2">
				<div>
					{#if submissionCode}
						<p class="text-xs font-semibold tracking-wide text-brand uppercase">
							{submissionDisplayName(submissionCode, submissionLabel)}
						</p>
					{/if}
					<h1 class="text-lg font-semibold text-ink">
						{formVersionId ? `${formTitle} (v${versionNumber})` : formTitle}
					</h1>
				</div>
				{#if status === 'draft' && serverRevision !== null && !editingLabel}
					<button
						type="button"
						onclick={() => (editingLabel = true)}
						class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-medium text-ink hover:bg-surface-subtle"
					>
						<Pencil class="h-3.5 w-3.5" aria-hidden="true" />
						<span>{submissionLabel ? 'Renombrar' : 'Poner nombre'}</span>
					</button>
				{/if}
			</div>

			{#if editingLabel}
				<form onsubmit={saveSubmissionLabel} class="mt-3 flex flex-wrap gap-2">
					<input
						type="text"
						maxlength="120"
						bind:value={labelDraft}
						placeholder="Ej. Relevamiento A"
						class="touch-target min-w-[200px] flex-1 rounded-lg border border-border bg-canvas px-3 text-sm text-ink"
					/>
					<button
						type="submit"
						disabled={busy}
						class="touch-target rounded-lg bg-brand px-3.5 text-xs font-semibold text-white"
					>
						Guardar nombre
					</button>
					<button
						type="button"
						onclick={() => {
							editingLabel = false;
							labelDraft = submissionLabel;
						}}
						class="touch-target rounded-lg border border-border bg-canvas px-3 text-xs text-ink"
					>
						Cancelar
					</button>
				</form>
			{/if}

			{#if schema.sections.length > 0}
				<div class="mt-3">
					<div class="mb-1.5 flex justify-between text-xs text-ink-muted">
						<span>
							{isSummaryStep
								? 'Resumen y cierre'
								: `Sección ${currentStep + 1} de ${schema.sections.length}: ${currentSection?.title}`}
						</span>
						<span>
							{Math.round(((Math.min(currentStep, schema.sections.length)) / schema.sections.length) * 100)}%
						</span>
					</div>
					<div class="h-2 overflow-hidden rounded-full bg-surface-subtle">
						<div
							class="h-full bg-brand transition-all"
							style="width: {((Math.min(currentStep, schema.sections.length)) / schema.sections.length) * 100}%"
						></div>
					</div>
				</div>
			{/if}
		</header>

		{#if status === 'draft' && currentStep === 0}
			<section class="rounded-xl border border-border bg-surface p-4 sm:p-5">
				<h2 class="text-sm font-semibold text-ink">Modalidad de participación</h2>
				<div class="mt-2.5 flex flex-wrap gap-2">
					{#if session.activeProject?.config?.allow_anonymous !== false}
						<button
							type="button"
							onclick={() => setParticipationMode('anonymous')}
							class="touch-target rounded-lg border px-3.5 text-xs font-semibold {participationMode === 'anonymous'
								? 'border-brand bg-brand-soft text-brand'
								: 'border-border bg-canvas text-ink-muted'}"
						>
							Anónima (recomendada)
						</button>
					{/if}
					<button
						type="button"
						onclick={() => setParticipationMode('voluntary')}
						class="touch-target rounded-lg border px-3.5 text-xs font-semibold {participationMode === 'voluntary'
							? 'border-brand bg-brand-soft text-brand'
							: 'border-border bg-canvas text-ink-muted'}"
					>
						Con datos voluntarios
					</button>
				</div>

				{#if confirmAnonymousSwitch}
					<div class="mt-3 rounded-lg border border-accent bg-accent-soft p-3 text-xs text-accent">
						<p>Cambiar a modalidad anónima eliminará los datos voluntarios ingresados en este borrador.</p>
						<div class="mt-2 flex gap-2">
							<button
								type="button"
								onclick={() => setParticipationMode('anonymous')}
								class="rounded bg-accent px-3 py-1 font-semibold text-white"
							>
								Confirmar cambio
							</button>
							<button
								type="button"
								onclick={() => (confirmAnonymousSwitch = false)}
								class="rounded border border-border bg-surface px-3 py-1 text-ink"
							>
								Mantener voluntaria
							</button>
						</div>
					</div>
				{/if}

				{#if participationMode === 'voluntary'}
					<div class="mt-4 grid gap-3 border-t border-border pt-3 sm:grid-cols-3">
						<div>
							<label for="vol-nombre" class="mb-1 block text-xs font-medium text-ink">
								Nombre o alias (opcional)
							</label>
							<input
								id="vol-nombre"
								type="text"
								bind:value={voluntaryData.nombre_o_alias}
								oninput={() => {
									voluntaryDirty = true;
									scheduleSync();
								}}
								maxlength="200"
								class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm"
							/>
						</div>
						<div>
							<label for="vol-contacto" class="mb-1 block text-xs font-medium text-ink">
								Contacto (opcional)
							</label>
							<input
								id="vol-contacto"
								type="text"
								bind:value={voluntaryData.contacto}
								oninput={() => {
									voluntaryDirty = true;
									scheduleSync();
								}}
								maxlength="200"
								class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm"
							/>
						</div>
						<div>
							<label for="vol-ref" class="mb-1 block text-xs font-medium text-ink">
								Referencia barrial (opcional)
							</label>
							<input
								id="vol-ref"
								type="text"
								bind:value={voluntaryData.referencia_barrial}
								oninput={() => {
									voluntaryDirty = true;
									scheduleSync();
								}}
								maxlength="200"
								class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm"
							/>
						</div>
					</div>
				{/if}
			</section>
		{/if}

		<!-- Sección actual o Resumen -->
		{#if !isSummaryStep && currentSection}
			<section class="space-y-4 rounded-xl border border-border bg-surface p-4 sm:p-6">
				<h2 class="text-base font-semibold text-ink">{currentSection.title}</h2>
				{#each currentSection.questions as q (q.id)}
					{#if isQuestionVisible(q, answers)}
						<div class="space-y-2 border-t border-border pt-4 first:border-t-0 first:pt-0">
							<p class="text-sm font-medium text-ink">
								{q.label}
								{#if q.required}
									<span class="ml-1 text-danger" aria-label="obligatoria">*</span>
								{/if}
							</p>
							{#if q.help_text}
								<p class="text-xs text-ink-muted">{q.help_text}</p>
							{/if}

							{#if q.question_type === 'single_choice'}
								<div class="space-y-1.5">
									{#each q.options ?? [] as opt (opt.id)}
										<label class="touch-target flex cursor-pointer items-center gap-2.5 rounded-lg border border-border bg-canvas px-3 py-2 text-sm">
											<input
												type="radio"
												name={q.id}
												disabled={isReadOnly(q)}
												checked={answers[q.id] === opt.id}
												onchange={() => setAnswer(q.id, opt.id)}
											/>
											<span>{opt.label}</span>
										</label>
									{/each}
									{#if q.allow_other}
										<label class="touch-target flex cursor-pointer items-center gap-2.5 rounded-lg border border-border bg-canvas px-3 py-2 text-sm">
											<input
												type="radio"
												name={q.id}
												disabled={isReadOnly(q)}
												checked={answers[q.id] === '__other__'}
												onchange={() => setAnswer(q.id, '__other__')}
											/>
											<span>Otros</span>
										</label>
										{#if answers[q.id] === '__other__'}
											<input
												type="text"
												disabled={isReadOnly(q)}
												value={(answers[`${q.id}__other`] as string) ?? ''}
												oninput={(e) => setAnswer(`${q.id}__other`, (e.currentTarget as HTMLInputElement).value)}
												placeholder="Especificar…"
												class="touch-target w-full rounded-lg border border-border bg-surface px-3 text-sm"
											/>
										{/if}
									{/if}
								</div>
							{:else if q.question_type === 'multi_choice'}
								{@const selected = Array.isArray(answers[q.id]) ? (answers[q.id] as string[]) : []}
								<div class="grid gap-1.5 sm:grid-cols-2">
									{#each q.options ?? [] as opt (opt.id)}
										<label class="touch-target flex cursor-pointer items-center gap-2.5 rounded-lg border border-border bg-canvas px-3 py-2 text-sm">
											<input
												type="checkbox"
												disabled={isReadOnly(q)}
												checked={selected.includes(opt.id)}
												onchange={() => toggleMultiOption(q.id, opt.id)}
											/>
											<span>{opt.label}</span>
										</label>
									{/each}
									{#if q.allow_other}
										<label class="touch-target flex cursor-pointer items-center gap-2.5 rounded-lg border border-border bg-canvas px-3 py-2 text-sm sm:col-span-2">
											<input
												type="checkbox"
												disabled={isReadOnly(q)}
												checked={selected.includes('__other__')}
												onchange={() => toggleMultiOption(q.id, '__other__')}
											/>
											<span>Otros</span>
										</label>
										{#if selected.includes('__other__')}
											<input
												type="text"
												disabled={isReadOnly(q)}
												value={(answers[`${q.id}__other`] as string) ?? ''}
												oninput={(e) => setAnswer(`${q.id}__other`, (e.currentTarget as HTMLInputElement).value)}
												placeholder="Especificar otro equipamiento…"
												class="touch-target w-full rounded-lg border border-border bg-surface px-3 text-sm sm:col-span-2"
											/>
										{/if}
									{/if}
								</div>
							{:else if q.question_type === 'boolean'}
								<div class="flex gap-2">
									{#each [
										{ val: true, label: 'Sí' },
										{ val: false, label: 'No' }
									] as b (b.label)}
										<button
											type="button"
											disabled={isReadOnly(q)}
											onclick={() => setAnswer(q.id, b.val)}
											class="touch-target flex-1 rounded-lg border text-sm font-medium {answers[q.id] === b.val
												? 'border-brand bg-brand-soft text-brand'
												: 'border-border bg-canvas text-ink'}"
										>
											{b.label}
										</button>
									{/each}
								</div>
							{:else if q.question_type === 'scale'}
								{@const min = q.scale_min ?? 1}
								{@const max = q.scale_max ?? 5}
								<div class="space-y-1.5">
									<div class="flex flex-wrap gap-2">
										{#each Array.from({ length: max - min + 1 }, (_, i) => min + i) as n (n)}
											<button
												type="button"
												disabled={isReadOnly(q)}
												onclick={() => setAnswer(q.id, n)}
												class="touch-target min-w-12 flex-1 rounded-lg border text-sm font-semibold {answers[q.id] === n
													? 'border-brand bg-brand text-white'
													: 'border-border bg-canvas text-ink'}"
											>
												{n}
											</button>
										{/each}
									</div>
									{#if q.scale_min_label || q.scale_max_label}
										<div class="flex justify-between text-xs text-ink-muted">
											<span>{q.scale_min_label ?? ''}</span>
											<span>{q.scale_max_label ?? ''}</span>
										</div>
									{/if}
								</div>
							{:else if q.question_type === 'select'}
								<div class="space-y-1.5">
									<select
										disabled={isReadOnly(q)}
										value={(answers[q.id] as string) ?? ''}
										onchange={(e) => setAnswer(q.id, (e.currentTarget as HTMLSelectElement).value)}
										class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm"
									>
										<option value="">Seleccionar…</option>
										{#each q.options ?? [] as opt (opt.id)}
											<option value={opt.id}>{opt.label}</option>
										{/each}
										{#if q.allow_other}
											<option value="__other__">Otros</option>
										{/if}
									</select>
									{#if q.allow_other && answers[q.id] === '__other__'}
										<input
											type="text"
											disabled={isReadOnly(q)}
											value={(answers[`${q.id}__other`] as string) ?? ''}
											oninput={(e) =>
												setAnswer(`${q.id}__other`, (e.currentTarget as HTMLInputElement).value)}
											placeholder="Especificar…"
											class="touch-target w-full rounded-lg border border-border bg-surface px-3 text-sm"
										/>
									{/if}
								</div>
							{:else if q.question_type === 'number'}
								<input
									type="number"
									disabled={isReadOnly(q)}
									value={(answers[q.id] as number | undefined) ?? ''}
									oninput={(e) => {
										const raw = (e.currentTarget as HTMLInputElement).value;
										setAnswer(q.id, raw === '' ? null : Number(raw));
									}}
									class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm"
								/>
							{:else if q.question_type === 'long_text'}
								<textarea
									rows="3"
									disabled={isReadOnly(q)}
									value={(answers[q.id] as string) ?? ''}
									oninput={(e) => setAnswer(q.id, (e.currentTarget as HTMLTextAreaElement).value)}
									class="w-full rounded-lg border border-border bg-canvas p-3 text-sm"
								></textarea>
							{:else if q.question_type === 'file'}
								{@const attachedIds = Array.isArray(answers[q.id]) ? (answers[q.id] as string[]) : []}
								<div class="space-y-2">
									{#if !isReadOnly(q)}
										<div class="flex flex-wrap gap-2">
											<label class="touch-target inline-flex cursor-pointer items-center gap-2 rounded-lg border border-dashed border-brand bg-brand-soft/40 px-3.5 text-xs font-semibold text-brand">
												<span>Tomar foto</span>
												<input
													type="file"
													accept="image/*"
													capture="environment"
													onchange={(e) => handleSurveyFileUpload(q.id, e)}
													class="sr-only"
												/>
											</label>
											<label class="touch-target inline-flex cursor-pointer items-center gap-2 rounded-lg border border-border bg-canvas px-3.5 text-xs font-semibold text-ink hover:bg-surface-subtle">
												<span>Elegir de galería</span>
												<input
													type="file"
													accept="image/*"
													onchange={(e) => handleSurveyFileUpload(q.id, e)}
													class="sr-only"
												/>
											</label>
										</div>
									{/if}
									{#if attachedIds.length > 0}
										<div class="flex flex-wrap gap-2">
											{#each attachedIds as fid, idx (fid)}
												<div class="group relative h-20 w-20 overflow-hidden rounded-lg border border-border bg-canvas">
													<button
														type="button"
														onclick={() =>
															(lightboxPhoto = {
																url: `/api/v1/files/${fid}`,
																label: `${q.label} · Foto ${idx + 1}`
															})}
														class="block h-full w-full"
													>
														<img
															src="/api/v1/files/{fid}?variant=thumb"
															alt="Adjunto de encuesta {idx + 1}"
															loading="lazy"
															class="h-full w-full object-cover transition group-hover:scale-105"
														/>
													</button>
													{#if !isReadOnly(q)}
														<button
															type="button"
															disabled={busy}
															onclick={() => handleRemoveSurveyFile(q.id, fid)}
															aria-label="Eliminar adjunto {idx + 1}"
															class="absolute top-1 right-1 inline-flex h-6 w-6 items-center justify-center rounded bg-ink/80 text-white hover:bg-danger"
														>
															<Trash2 class="h-3 w-3" aria-hidden="true" />
														</button>
													{/if}
												</div>
											{/each}
										</div>
									{/if}
								</div>
							{:else}
								<input
									type="text"
									disabled={isReadOnly(q)}
									value={(answers[q.id] as string) ?? ''}
									oninput={(e) => setAnswer(q.id, (e.currentTarget as HTMLInputElement).value)}
									class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm"
								/>
							{/if}
						</div>
					{/if}
				{/each}
			</section>
		{:else}
			<!-- Resumen y finalización / Lectura / Admin edit -->
			<section class="space-y-4 rounded-xl border border-border bg-surface p-4 sm:p-6">
				<div class="flex flex-wrap items-center justify-between gap-2">
					<h2 class="text-base font-semibold text-ink">Resumen del relevamiento</h2>
					{#if status !== 'draft' && session.isAdmin && !adminEditOpen}
						<button
							type="button"
							onclick={() => {
								adminEditSnapshot = structuredClone($state.snapshot(answers));
								adminEditOpen = true;
							}}
							class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-brand bg-brand-soft px-3 text-xs font-semibold text-brand"
						>
							<Pencil class="h-3.5 w-3.5" aria-hidden="true" />
							<span>Corregir (Admin)</span>
						</button>
					{/if}
				</div>

				{#if status === 'draft' && mustValidateSurvey && missingRequired.length > 0}
					<div class="rounded-lg border border-danger-border bg-danger-soft p-3.5 text-xs text-danger">
						<p class="font-semibold">Faltan preguntas obligatorias:</p>
						<ul class="mt-1.5 list-disc space-y-1 pl-4">
							{#each missingRequired as m (m.questionId)}
								<li>
									<button
										type="button"
										onclick={() => (currentStep = m.sectionIndex)}
										class="underline"
									>
										{m.sectionTitle}: {m.label}
									</button>
								</li>
							{/each}
						</ul>
					</div>
				{/if}

				{#if adminEditOpen}
					<form onsubmit={handleAdminEdit} class="space-y-4 rounded-xl border border-brand-border bg-canvas p-4">
						<p class="text-xs font-semibold text-brand uppercase">
							Corrección administrativa auditada
						</p>
						<div class="grid gap-3 sm:grid-cols-2">
							<div class="sm:col-span-2">
								<label for="admin-reason" class="mb-1 block text-xs font-medium text-ink">
									Motivo de la corrección (obligatorio, mín. 5 caracteres)
								</label>
								<input
									id="admin-reason"
									type="text"
									bind:value={adminReason}
									required
									minlength="5"
									maxlength="500"
									class="touch-target w-full rounded-lg border border-border bg-surface px-3 text-sm"
								/>
							</div>
							<div>
								<label for="admin-status" class="mb-1 block text-xs font-medium text-ink">
									Estado resultante
								</label>
								<select
									id="admin-status"
									bind:value={adminTargetStatus}
									class="touch-target w-full rounded-lg border border-border bg-surface px-3 text-sm"
								>
									<option value="reviewed">Revisado</option>
									<option value="finalized">Finalizado</option>
									<option value="archived">Archivado</option>
								</select>
							</div>
						</div>

						<div class="space-y-2">
							<p class="text-xs font-medium text-ink-muted">
								Para corregir una respuesta específica, navega a la sección correspondiente o edita comentarios abajo:
							</p>
							<div class="flex flex-wrap gap-1.5">
								{#each schema.sections as sec, idx (sec.id)}
									<button
										type="button"
										onclick={() => (currentStep = idx)}
										class="rounded border border-border bg-surface px-2.5 py-1 text-xs text-ink"
									>
										{idx + 1}. {sec.title}
									</button>
								{/each}
							</div>
						</div>

						<div class="flex gap-2">
							<button
								type="button"
								onclick={() => {
									if (adminEditSnapshot) {
										answers = adminEditSnapshot;
										adminEditSnapshot = null;
									}
									adminEditOpen = false;
								}}
								class="touch-target rounded-lg border border-border bg-surface px-4 text-xs font-medium text-ink"
							>
								Cancelar
							</button>
							<button
								type="submit"
								disabled={busy}
								class="touch-target rounded-lg bg-brand px-4 text-xs font-semibold text-white"
							>
								{busy ? 'Guardando…' : 'Guardar corrección auditada'}
							</button>
						</div>
					</form>
				{/if}

				<div class="space-y-3">
					{#each schema.sections as sec, idx (sec.id)}
						<div class="rounded-lg border border-border bg-canvas p-3.5">
							<div class="flex items-center justify-between gap-2">
								<h3 class="text-xs font-semibold text-ink uppercase">{sec.title}</h3>
								{#if status === 'draft' || adminEditOpen}
									<button
										type="button"
										onclick={() => (currentStep = idx)}
										class="text-xs font-medium text-brand underline"
									>
										Editar
									</button>
								{/if}
							</div>
							<dl class="mt-2 space-y-2 text-xs">
								{#each sec.questions as q (q.id)}
									{#if isQuestionVisible(q, answers)}
										<div>
											<dt class="font-medium text-ink-muted">{q.label}:</dt>
											<dd class="mt-0.5 text-ink">
												{#if q.question_type === 'file'}
													{@const fileIds = Array.isArray(answers[q.id]) ? (answers[q.id] as string[]) : []}
													{#if fileIds.length === 0}
														<span>—</span>
													{:else}
														<div class="mt-1.5 flex flex-wrap gap-2">
															{#each fileIds as fid, idx (fid)}
																<button
																	type="button"
																	onclick={() =>
																		(lightboxPhoto = {
																			url: `/api/v1/files/${fid}`,
																			label: `${q.label} · Foto ${idx + 1}`
																		})}
																	class="group block h-20 w-20 overflow-hidden rounded-lg border border-border bg-surface"
																>
																	<img
																		src="/api/v1/files/{fid}?variant=thumb"
																		alt="Adjunto {idx + 1}"
																		loading="lazy"
																		class="h-full w-full object-cover transition group-hover:scale-105"
																	/>
																</button>
															{/each}
														</div>
													{/if}
												{:else}
													{formatAnswer(q, answers)}
												{/if}
											</dd>
										</div>
									{/if}
								{/each}
							</dl>
						</div>
					{/each}
				</div>

				{#if linkedFeatures.length > 0}
					<div class="space-y-3 border-t border-border pt-4">
						<div class="flex items-center justify-between gap-2">
							<h3 class="text-xs font-semibold text-ink uppercase">
								Puntos y fotografías en mapa ({linkedFeatures.length})
							</h3>
							<a
								href="/mapa?submission={encodeURIComponent(submissionId)}"
								class="text-xs font-semibold text-brand hover:underline"
							>
								Ver en mapa
							</a>
						</div>
						<div class="grid gap-3 sm:grid-cols-2">
							{#each linkedFeatures as feat (feat.id)}
								<article class="rounded-lg border border-border bg-canvas p-3 text-xs">
									<div class="flex items-center gap-2">
										<span
											class="h-2.5 w-2.5 shrink-0 rounded-full border border-black/15"
											style="background-color: {feat.properties.category_snapshot?.color ?? '#1F5C45'}"
										></span>
										<span class="font-semibold text-ink">
											{feat.properties.category_snapshot?.label ?? 'Punto'}
										</span>
									</div>
									<p class="mt-1 text-ink-muted">
										{feat.properties.comment || 'Sin comentario registrado.'}
									</p>
									{#if feat.properties.photos.length > 0}
										<div class="mt-2 flex flex-wrap gap-2">
											{#each feat.properties.photos as photo, idx (photo.id)}
												<button
													type="button"
													onclick={() =>
														(lightboxPhoto = {
															url: photo.url,
															label: `${feat.properties.category_snapshot?.label ?? 'Punto'} · Foto ${idx + 1}`
														})}
													class="group block h-20 w-20 overflow-hidden rounded-lg border border-border bg-surface"
												>
													<img
														src={photo.thumb_url}
														alt="Foto de punto {idx + 1}"
														loading="lazy"
														class="h-full w-full object-cover transition group-hover:scale-105"
													/>
												</button>
											{/each}
										</div>
									{/if}
								</article>
							{/each}
						</div>
					</div>
				{/if}
			</section>
		{/if}

		<!-- Navegación inferior del flujo -->
		<footer class="flex flex-wrap items-center justify-between gap-3">
			<button
				type="button"
				disabled={currentStep === 0}
				onclick={() => (currentStep = Math.max(0, currentStep - 1))}
				class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-4 text-sm font-medium text-ink disabled:opacity-40"
			>
				<ArrowLeft class="h-4 w-4" aria-hidden="true" />
				<span>Anterior</span>
			</button>

			{#if !isSummaryStep}
				<button
					type="button"
					onclick={() => (currentStep = Math.min(schema.sections.length, currentStep + 1))}
					class="touch-target inline-flex items-center gap-1.5 rounded-lg bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover"
				>
					<span>{currentStep === schema.sections.length - 1 ? 'Ir al resumen' : 'Siguiente'}</span>
					<ArrowRight class="h-4 w-4" aria-hidden="true" />
				</button>
			{:else if status === 'draft'}
				<button
					type="button"
					disabled={busy || (mustValidateSurvey && missingRequired.length > 0)}
					onclick={handleFinalize}
					class="touch-target inline-flex items-center gap-2 rounded-lg bg-brand px-5 text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-50"
				>
					<CheckCircle2 class="h-4 w-4" aria-hidden="true" />
					<span>{busy ? 'Finalizando…' : 'Finalizar relevamiento'}</span>
				</button>
			{/if}
		</footer>
	</div>

	<ModalDialog
		open={lightboxPhoto !== null}
		title={lightboxPhoto?.label ?? 'Fotografía adjunta'}
		size="xl"
		onclose={() => (lightboxPhoto = null)}
	>
		{#if lightboxPhoto}
			<div class="space-y-3">
				<img
					src={lightboxPhoto.url}
					alt={lightboxPhoto.label}
					class="mx-auto max-h-[72dvh] w-auto rounded-xl object-contain"
				/>
				<div class="flex justify-end">
					<a
						href={lightboxPhoto.url}
						target="_blank"
						rel="noopener noreferrer"
						class="touch-target inline-flex items-center gap-1.5 rounded-xl border border-border bg-canvas px-4 text-xs font-semibold text-ink hover:bg-surface-subtle"
					>
						<ExternalLink class="h-3.5 w-3.5" aria-hidden="true" />
						<span>Abrir imagen original</span>
					</a>
				</div>
			</div>
		{/if}
	</ModalDialog>

	<ModalDialog
		bind:open={confirmDeleteOpen}
		title="¿Eliminar relevamiento?"
		subtitle={submissionCode ? submissionDisplayName(submissionCode, submissionLabel) : undefined}
		size="sm"
	>
		<div class="space-y-4 text-sm text-ink-muted">
			<p>
				Se eliminarán sus respuestas, {featureCount} {featureCount === 1 ? 'punto' : 'puntos'} en el mapa y todas las fotografías asociadas. Esta acción no se puede deshacer.
			</p>
			<div class="flex justify-end gap-2">
				<button
					type="button"
					onclick={() => (confirmDeleteOpen = false)}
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
	</ModalDialog>
{/if}
