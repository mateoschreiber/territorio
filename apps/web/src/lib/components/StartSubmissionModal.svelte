<script lang="ts">
	import { goto } from '$app/navigation';
	import { ClipboardList, MapPin } from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';
	import type { ParticipationMode, SubmissionDetailResponse } from '$lib/types';
	import ModalDialog from './ModalDialog.svelte';

	let {
		open = $bindable(false),
		projectId,
		publishedFormVersionId = null,
		participationMode = 'both',
		oncreated
	}: {
		open: boolean;
		projectId: string;
		publishedFormVersionId?: string | null;
		participationMode?: ParticipationMode;
		oncreated?: (detail: SubmissionDetailResponse, target: 'survey' | 'map') => void;
	} = $props();

	let label = $state('');
	let busy = $state(false);
	let errorMessage = $state('');

	$effect(() => {
		if (open) {
			errorMessage = '';
		}
	});

	async function startWith(target: 'survey' | 'map') {
		if (!projectId || busy) return;
		busy = true;
		errorMessage = '';
		try {
			const detail = await api.submissions.create(projectId, {
				label: label.trim() || undefined,
				form_version_id: publishedFormVersionId ?? undefined
			});
			session.setActiveSubmission(detail.submission.id);
			label = '';
			open = false;
			if (oncreated) {
				oncreated(detail, target);
			} else if (target === 'survey') {
				await goto(`/encuestas/relevamiento?id=${encodeURIComponent(detail.submission.id)}`);
			} else {
				await goto(`/mapa?submission=${encodeURIComponent(detail.submission.id)}`);
			}
		} catch (err) {
			errorMessage =
				err instanceof ApiClientError ? err.message : 'No se pudo iniciar el relevamiento.';
		} finally {
			busy = false;
		}
	}
</script>

<ModalDialog
	bind:open
	title="Iniciar relevamiento"
	subtitle="Se asignará un código correlativo automático (REL-00X) para agrupar encuesta y puntos."
	size="sm"
>
	<div class="space-y-4">
		<div>
			<label for="new-submission-label" class="mb-1.5 block text-xs font-semibold text-ink">
				Nombre o referencia (opcional)
			</label>
			<input
				id="new-submission-label"
				type="text"
				maxlength="120"
				bind:value={label}
				placeholder="Ej. Relevamiento A · Sector Norte"
				class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
			/>
		</div>

		{#if errorMessage}
			<div role="alert" class="rounded-xl border border-danger-border bg-danger-soft px-3 py-2 text-xs text-danger">
				{errorMessage}
			</div>
		{/if}

		<div class="flex flex-col gap-2 pt-1">
			{#if participationMode !== 'map_only' && publishedFormVersionId}
				<button
					type="button"
					disabled={busy}
					onclick={() => startWith('survey')}
					class="touch-target inline-flex w-full items-center justify-center gap-2 rounded-xl bg-brand px-4 text-sm font-semibold text-white transition hover:bg-brand-hover disabled:opacity-60"
				>
					<ClipboardList class="h-4 w-4" aria-hidden="true" />
					<span>{busy ? 'Creando…' : 'Empezar por encuesta'}</span>
				</button>
			{/if}

			{#if participationMode !== 'survey_only'}
				<button
					type="button"
					disabled={busy}
					onclick={() => startWith('map')}
					class="touch-target inline-flex w-full items-center justify-center gap-2 rounded-xl border border-border bg-surface px-4 text-sm font-semibold text-ink transition hover:bg-surface-subtle disabled:opacity-60"
				>
					<MapPin class="h-4 w-4 text-brand" aria-hidden="true" />
					<span>{busy ? 'Creando…' : 'Empezar por mapa'}</span>
				</button>
			{/if}
		</div>
	</div>
</ModalDialog>
