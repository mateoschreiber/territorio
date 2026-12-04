<script lang="ts">
	import { Download, FileSpreadsheet, FileText, MapPin, Package } from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import ModalDialog from './ModalDialog.svelte';

	let {
		open = $bindable(false),
		projectId,
		projectName
	}: {
		open: boolean;
		projectId: string;
		projectName: string;
	} = $props();

	let includeDrafts = $state(false);
	let busyKind = $state<string | null>(null);
	let errorMessage = $state('');

	type ExportOption = {
		kind: 'xlsx' | 'csv_submissions' | 'csv_features' | 'geojson' | 'gpkg';
		label: string;
		detail: string;
		icon: typeof FileSpreadsheet;
	};

	const options: ExportOption[] = [
		{
			kind: 'xlsx',
			label: 'Excel (.xlsx)',
			detail: 'Libro con 3 hojas: Relevamientos, Encuestas y Puntos en mapa.',
			icon: FileSpreadsheet
		},
		{
			kind: 'csv_submissions',
			label: 'CSV — Encuestas',
			detail: 'Tabla de relevamientos y respuestas para Excel o análisis.',
			icon: FileText
		},
		{
			kind: 'csv_features',
			label: 'CSV — Puntos de mapa',
			detail: 'Coordenadas WGS84, categoría, comentario y conteo de fotos.',
			icon: FileText
		},
		{
			kind: 'geojson',
			label: 'GeoJSON (.geojson)',
			detail: 'Capa vectorial RFC 7946 lista para QGIS o visor web.',
			icon: MapPin
		},
		{
			kind: 'gpkg',
			label: 'GeoPackage (.gpkg)',
			detail: 'Base GIS estándar para QGIS con capas puntos_mapa y relevamientos.',
			icon: Package
		}
	];

	async function runDownload(kind: ExportOption['kind']) {
		if (!projectId || busyKind) return;
		busyKind = kind;
		errorMessage = '';
		try {
			await api.exports.download(projectId, kind, includeDrafts);
		} catch (err) {
			errorMessage =
				err instanceof ApiClientError ? err.message : 'No se pudo descargar la exportación.';
		} finally {
			busyKind = null;
		}
	}
</script>

<ModalDialog
	bind:open
	title="Exportar datos del proyecto"
	subtitle={projectName}
	size="md"
>
	<div class="space-y-4">
		<div class="rounded-xl border border-brand-border bg-brand-soft/60 px-3.5 py-2.5 text-xs text-brand">
			Por privacidad, los datos voluntarios de contacto se omiten en las exportaciones.
		</div>

		<label class="flex cursor-pointer items-center gap-2.5 rounded-xl border border-border bg-canvas px-3.5 py-2.5 text-xs font-medium text-ink">
			<input type="checkbox" bind:checked={includeDrafts} class="h-4 w-4 accent-brand" />
			<span>Incluir borradores (por defecto solo finalizados y revisados)</span>
		</label>

		{#if errorMessage}
			<div role="alert" class="rounded-xl border border-danger-border bg-danger-soft px-3.5 py-2.5 text-xs text-danger">
				{errorMessage}
			</div>
		{/if}

		<div class="space-y-2">
			{#each options as opt (opt.kind)}
				{@const Icon = opt.icon}
				<button
					type="button"
					disabled={busyKind !== null}
					onclick={() => runDownload(opt.kind)}
					class="touch-target flex w-full items-center justify-between gap-3 rounded-xl border border-border bg-surface px-3.5 py-3 text-left transition hover:border-brand-border hover:bg-canvas disabled:opacity-60"
				>
					<div class="flex min-w-0 items-center gap-3">
						<div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-brand-soft text-brand">
							<Icon class="h-4 w-4" aria-hidden="true" />
						</div>
						<div class="min-w-0">
							<p class="text-sm font-semibold text-ink">{opt.label}</p>
							<p class="text-xs text-ink-muted">{opt.detail}</p>
						</div>
					</div>
					<span class="inline-flex shrink-0 items-center gap-1 text-xs font-semibold text-brand">
						<Download class="h-4 w-4" aria-hidden="true" />
						<span>{busyKind === opt.kind ? 'Generando…' : 'Bajar'}</span>
					</span>
				</button>
			{/each}
		</div>
	</div>
</ModalDialog>
