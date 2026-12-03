<script lang="ts">
	import { onDestroy, onMount } from 'svelte';
	import { page } from '$app/state';
	import {
		MapPin,
		Crosshair,
		List,
		Map as MapIcon,
		Plus,
		Camera,
		Trash2,
		X,
		CheckCircle2,
		AlertCircle,
		Sparkles,
		Pencil,
		SlidersHorizontal
	} from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';
	import { formatDate } from '$lib/format';
	import type {
		CaptureMethod,
		GeoFeature,
		MarkerTypeDto,
		SubmissionStatus
	} from '$lib/types';

	type MapLibreModule = typeof import('maplibre-gl');
	type MapInstance = import('maplibre-gl').Map;

	let linkedSubmissionId = $derived(page.url.searchParams.get('submission') ?? '');

	let mapContainer = $state<HTMLDivElement | null>(null);
	let mapReady = $state(false);
	let mapInstance: MapInstance | null = null;
	let maplibreRef: MapLibreModule | null = null;

	let mobileView = $state<'map' | 'list'>('map');
	let desktopTab = $state<'list' | 'capture' | 'categories'>('list');
	let mobileSheetOpen = $state<'none' | 'capture' | 'detail' | 'categories'>('none');

	let markerTypes = $state<MarkerTypeDto[]>([]);
	let features = $state<GeoFeature[]>([]);
	let truncated = $state(false);
	let filterCategoryId = $state('');
	let filterStatus = $state<SubmissionStatus | ''>('');

	let selectedFeature = $state<GeoFeature | null>(null);
	let loading = $state(false);
	let busy = $state(false);
	let errorMessage = $state('');
	let successMessage = $state('');

	// Capture form state
	let captureFeatureId = $state('');
	let captureSubmissionId = $state<string | null>(null);
	let captureRevision = $state<number | null>(null);
	let captureMarkerTypeId = $state('');
	let captureComment = $state('');
	let captureMethod = $state<CaptureMethod>('manual');
	let captureAccuracy = $state<number | null>(null);
	let captureOriginalFix = $state<[number, number] | null>(null);
	let captureLon = $state(-57.5759);
	let captureLat = $state(-25.2637);
	let gpsLoading = $state(false);
	let pendingPhotos = $state<File[]>([]);
	let activeFeaturePhotos = $state<GeoFeature['properties']['photos']>([]);
	let confirmDeleteFeature = $state(false);
	let confirmDeleteCatId = $state<string | null>(null);

	// Admin edit on finalized feature
	let adminFeatureReason = $state('');

	// Category form (Admin)
	let newCatLabel = $state('');
	let newCatColor = $state('#1F5C45');
	let newCatReqPhoto = $state(false);
	let newCatReqComment = $state(false);
	let newCatMaxPhotos = $state(5);

	let moveDebounce: ReturnType<typeof setTimeout> | null = null;
	let lastProjectId: string | null = null;

	const activeCategories = $derived(markerTypes.filter((m) => m.active));
	const isCaptureMode = $derived(
		desktopTab === 'capture' || mobileSheetOpen === 'capture'
	);

	onMount(async () => {
		const pid = session.activeProjectId;
		if (pid) {
			lastProjectId = pid;
			await loadProjectMapData(pid);
		}
		await initMap();
	});

	onDestroy(() => {
		if (moveDebounce) clearTimeout(moveDebounce);
		mapInstance?.remove();
		mapInstance = null;
	});

	$effect(() => {
		const pid = session.activeProjectId;
		if (pid && pid !== lastProjectId) {
			lastProjectId = pid;
			selectedFeature = null;
			loadProjectMapData(pid).then(() => {
				if (mapInstance && session.activeProject?.config?.map?.center) {
					const [lon, lat] = session.activeProject.config.map.center;
					mapInstance.jumpTo({
						center: [lon, lat],
						zoom: session.activeProject.config.map.zoom ?? 13
					});
				}
				refreshFeatures();
			});
		}
	});

	async function initMap() {
		if (!mapContainer) return;
		const mod = await import('maplibre-gl');
		await import('maplibre-gl/dist/maplibre-gl.css');
		maplibreRef = mod.default as unknown as MapLibreModule;

		const cfgMap = session.activeProject?.config?.map;
		const center: [number, number] = cfgMap?.center ?? [-57.5759, -25.2637];
		const zoom = cfgMap?.zoom ?? 13;
		const tileUrl = cfgMap?.tile_url ?? 'https://tile.openstreetmap.org/{z}/{x}/{y}.png';
		const attribution = cfgMap?.attribution ?? '© OpenStreetMap contributors';

		captureLon = center[0];
		captureLat = center[1];

		const map = new maplibreRef.Map({
			container: mapContainer,
			center,
			zoom,
			style: {
				version: 8,
				sources: {
					osm: {
						type: 'raster',
						tiles: [tileUrl],
						tileSize: 256,
						attribution
					}
				},
				layers: [
					{
						id: 'osm-tiles',
						type: 'raster',
						source: 'osm'
					}
				]
			}
		});

		map.addControl(new maplibreRef.NavigationControl({ showCompass: false }), 'top-right');

		map.on('load', () => {
			map.addSource('territorio-features', {
				type: 'geojson',
				data: toGeoJsonCollection(features),
				cluster: true,
				clusterMaxZoom: 15,
				clusterRadius: 45
			});

			map.addLayer({
				id: 'clusters',
				type: 'circle',
				source: 'territorio-features',
				filter: ['has', 'point_count'],
				paint: {
					'circle-color': '#1F5C45',
					'circle-radius': ['step', ['get', 'point_count'], 18, 25, 24, 100, 30],
					'circle-stroke-width': 2,
					'circle-stroke-color': '#FFFFFF'
				}
			});

			map.addLayer({
				id: 'cluster-count',
				type: 'symbol',
				source: 'territorio-features',
				filter: ['has', 'point_count'],
				layout: {
					'text-field': ['get', 'point_count_abbreviated'],
					'text-size': 12
				},
				paint: {
					'text-color': '#FFFFFF'
				}
			});

			map.addLayer({
				id: 'unclustered-point',
				type: 'circle',
				source: 'territorio-features',
				filter: ['!', ['has', 'point_count']],
				paint: {
					'circle-color': ['coalesce', ['get', 'markerColor'], '#1F5C45'],
					'circle-radius': 9,
					'circle-stroke-width': 2.5,
					'circle-stroke-color': '#FFFFFF'
				}
			});

			map.on('click', 'clusters', async (e) => {
				const hits = map.queryRenderedFeatures(e.point, { layers: ['clusters'] });
				const clusterId = hits[0]?.properties?.cluster_id;
				if (clusterId === undefined) return;
				const src = map.getSource('territorio-features') as import('maplibre-gl').GeoJSONSource;
				const nextZoom = await src.getClusterExpansionZoom(clusterId);
				const coords = (hits[0].geometry as GeoJSON.Point).coordinates as [number, number];
				map.easeTo({ center: coords, zoom: nextZoom });
			});

			map.on('click', 'unclustered-point', (e) => {
				const id = e.features?.[0]?.properties?.id;
				const match = features.find((f) => f.id === id);
				if (match) openFeatureDetail(match);
			});

			map.on('mouseenter', 'unclustered-point', () => {
				map.getCanvas().style.cursor = 'pointer';
			});
			map.on('mouseleave', 'unclustered-point', () => {
				map.getCanvas().style.cursor = '';
			});

			map.on('moveend', () => {
				const c = map.getCenter();
				if (isCaptureMode) {
					updateCaptureCenter(c.lng, c.lat);
				}
				if (moveDebounce) clearTimeout(moveDebounce);
				moveDebounce = setTimeout(() => {
					refreshFeatures();
				}, 350);
			});

			mapReady = true;
			syncSourceData();
			refreshFeatures();
		});

		mapInstance = map;
	}

	function toGeoJsonCollection(list: GeoFeature[]): GeoJSON.FeatureCollection {
		return {
			type: 'FeatureCollection',
			features: list.map((f) => ({
				type: 'Feature',
				id: f.id,
				geometry: f.geometry,
				properties: {
					id: f.id,
					markerColor: f.properties.category_snapshot?.color ?? '#1F5C45',
					label: f.properties.category_snapshot?.label ?? ''
				}
			}))
		};
	}

	function syncSourceData() {
		if (!mapInstance || !mapReady) return;
		const src = mapInstance.getSource('territorio-features') as
			| import('maplibre-gl').GeoJSONSource
			| undefined;
		src?.setData(toGeoJsonCollection(features));
	}

	async function loadProjectMapData(projectId: string) {
		loading = true;
		errorMessage = '';
		try {
			const mtRes = await api.markerTypes.list(projectId);
			markerTypes = mtRes.marker_types;
			if (!captureMarkerTypeId && activeCategories.length > 0) {
				captureMarkerTypeId = activeCategories[0].id;
			}
			await refreshFeatures();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'Error cargando mapa.';
		} finally {
			loading = false;
		}
	}

	async function refreshFeatures() {
		const pid = session.activeProjectId;
		if (!pid) return;
		let bbox: string | undefined;
		if (mapInstance && mapReady) {
			const b = mapInstance.getBounds();
			bbox = `${b.getWest().toFixed(6)},${b.getSouth().toFixed(6)},${b.getEast().toFixed(6)},${b.getNorth().toFixed(6)}`;
		}
		try {
			const res = await api.features.list(pid, {
				bbox,
				category: filterCategoryId || undefined,
				submission_id: linkedSubmissionId || undefined,
				status: filterStatus || undefined,
				limit: 500
			});
			features = res.features;
			truncated = res.truncated;
			syncSourceData();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'Error cargando marcadores.';
		}
	}

	function updateCaptureCenter(lon: number, lat: number) {
		captureLon = Number(lon.toFixed(6));
		captureLat = Number(lat.toFixed(6));
		if (captureMethod === 'gps' && captureOriginalFix) {
			const moved =
				Math.abs(captureLon - captureOriginalFix[0]) > 0.00002 ||
				Math.abs(captureLat - captureOriginalFix[1]) > 0.00002;
			if (moved) {
				captureMethod = 'gps_adjusted';
			}
		}
	}

	function startNewCapture() {
		errorMessage = '';
		successMessage = '';
		selectedFeature = null;
		captureFeatureId = crypto.randomUUID();
		captureSubmissionId = linkedSubmissionId || null;
		captureRevision = null;
		captureMarkerTypeId = activeCategories[0]?.id ?? '';
		captureComment = '';
		captureMethod = 'manual';
		captureAccuracy = null;
		captureOriginalFix = null;
		pendingPhotos = [];
		activeFeaturePhotos = [];
		if (mapInstance) {
			const c = mapInstance.getCenter();
			captureLon = Number(c.lng.toFixed(6));
			captureLat = Number(c.lat.toFixed(6));
		}
		desktopTab = 'capture';
		mobileSheetOpen = 'capture';
	}

	function openFeatureDetail(f: GeoFeature) {
		selectedFeature = f;
		captureFeatureId = f.id;
		captureSubmissionId = f.properties.submission_id;
		captureRevision = f.properties.revision;
		captureMarkerTypeId = f.properties.marker_type_id;
		captureComment = f.properties.comment;
		captureMethod = f.properties.capture_method;
		captureAccuracy = f.properties.accuracy_m;
		captureOriginalFix = f.properties.original_fix;
		captureLon = f.geometry.coordinates[0];
		captureLat = f.geometry.coordinates[1];
		activeFeaturePhotos = [...f.properties.photos];
		pendingPhotos = [];
		confirmDeleteFeature = false;
		adminFeatureReason = '';
		mobileSheetOpen = 'detail';
		mapInstance?.easeTo({ center: f.geometry.coordinates, zoom: Math.max(mapInstance.getZoom(), 16) });
	}

	function requestGpsFix() {
		if (!('geolocation' in navigator)) {
			errorMessage = 'Este dispositivo no expone geolocalización; usa la ubicación manual en el mapa.';
			return;
		}
		gpsLoading = true;
		errorMessage = '';
		navigator.geolocation.getCurrentPosition(
			(pos) => {
				gpsLoading = false;
				const lon = Number(pos.coords.longitude.toFixed(6));
				const lat = Number(pos.coords.latitude.toFixed(6));
				captureLon = lon;
				captureLat = lat;
				captureMethod = 'gps';
				captureAccuracy = Math.round(pos.coords.accuracy);
				captureOriginalFix = [lon, lat];
				mapInstance?.easeTo({ center: [lon, lat], zoom: 17 });
			},
			() => {
				gpsLoading = false;
				captureMethod = 'manual';
				captureAccuracy = null;
				captureOriginalFix = null;
				errorMessage = 'No se pudo obtener GPS (permiso denegado o señal débil). Posiciona el mapa manualmente.';
			},
			{ enableHighAccuracy: true, timeout: 10000, maximumAge: 0 }
		);
	}

	function confirmMapCenter() {
		if (!mapInstance) return;
		const c = mapInstance.getCenter();
		updateCaptureCenter(c.lng, c.lat);
		successMessage = `Ubicación confirmada (${captureLat}, ${captureLon}).`;
	}

	function handlePhotoSelect(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const files = input.files ? Array.from(input.files) : [];
		if (files.length === 0) return;
		pendingPhotos = [...pendingPhotos, ...files];
		input.value = '';
	}

	async function saveCapturedFeature(event: SubmitEvent) {
		event.preventDefault();
		const pid = session.activeProjectId;
		if (!pid || !captureMarkerTypeId) return;
		busy = true;
		errorMessage = '';
		successMessage = '';
		try {
			const saved = await api.features.upsert(pid, captureFeatureId, {
				submission_id: captureSubmissionId,
				marker_type_id: captureMarkerTypeId,
				lon: captureLon,
				lat: captureLat,
				capture_method: captureMethod,
				accuracy_m: captureMethod === 'manual' ? null : captureAccuracy,
				original_fix: captureMethod === 'gps_adjusted' ? captureOriginalFix : null,
				comment: captureComment,
				expected_revision: captureRevision ?? undefined
			});
			captureSubmissionId = saved.properties.submission_id;
			captureRevision = saved.properties.revision;

			for (const file of pendingPhotos) {
				const uploaded = await api.files.uploadFeaturePhoto(pid, saved.id, file);
				activeFeaturePhotos = [...activeFeaturePhotos, uploaded];
			}
			pendingPhotos = [];
			successMessage = 'Punto guardado en el servidor.';
			await refreshFeatures();
			const updated = features.find((f) => f.id === saved.id) ?? saved;
			openFeatureDetail(updated);
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo guardar el punto.';
		} finally {
			busy = false;
		}
	}

	async function finalizeMapSubmission() {
		const pid = session.activeProjectId;
		if (!pid || !selectedFeature) return;
		busy = true;
		errorMessage = '';
		try {
			const sub = await api.submissions.get(pid, selectedFeature.properties.submission_id);
			await api.submissions.finalize(pid, sub.submission.id, sub.submission.revision);
			successMessage = 'Relevamiento de mapa finalizado.';
			await refreshFeatures();
			selectedFeature = null;
			mobileSheetOpen = 'none';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo finalizar el relevamiento.';
		} finally {
			busy = false;
		}
	}

	async function handleDeleteFeature() {
		const pid = session.activeProjectId;
		if (!pid || !selectedFeature) return;
		busy = true;
		errorMessage = '';
		try {
			await api.features.remove(pid, selectedFeature.id);
			selectedFeature = null;
			confirmDeleteFeature = false;
			mobileSheetOpen = 'none';
			successMessage = 'Marcador eliminado.';
			await refreshFeatures();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo eliminar el punto.';
		} finally {
			busy = false;
		}
	}

	async function handleDeletePhoto(fileId: string) {
		const pid = session.activeProjectId;
		if (!pid) return;
		busy = true;
		errorMessage = '';
		try {
			await api.files.remove(pid, fileId);
			activeFeaturePhotos = activeFeaturePhotos.filter((p) => p.id !== fileId);
			await refreshFeatures();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo borrar la foto.';
		} finally {
			busy = false;
		}
	}

	async function handleAdminEditFeature(event: SubmitEvent) {
		event.preventDefault();
		const pid = session.activeProjectId;
		if (!pid || !selectedFeature) return;
		busy = true;
		errorMessage = '';
		try {
			const updated = await api.features.adminEdit(pid, selectedFeature.id, {
				marker_type_id: captureMarkerTypeId,
				comment: captureComment,
				reason: adminFeatureReason,
				expected_revision: selectedFeature.properties.revision
			});
			adminFeatureReason = '';
			successMessage = 'Corrección administrativa registrada en auditoría.';
			await refreshFeatures();
			openFeatureDetail(updated);
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo corregir el punto.';
		} finally {
			busy = false;
		}
	}

	// --- Admin categories ---
	async function seedDefaultCategories() {
		const pid = session.activeProjectId;
		if (!pid) return;
		busy = true;
		errorMessage = '';
		try {
			const res = await api.markerTypes.seedDefault(pid);
			markerTypes = res.marker_types;
			if (!captureMarkerTypeId && activeCategories.length > 0) {
				captureMarkerTypeId = activeCategories[0].id;
			}
			successMessage = 'Categorías base de Villa Cándida cargadas.';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudieron cargar las categorías.';
		} finally {
			busy = false;
		}
	}

	async function handleCreateCategory(event: SubmitEvent) {
		event.preventDefault();
		const pid = session.activeProjectId;
		if (!pid || !newCatLabel.trim()) return;
		busy = true;
		errorMessage = '';
		try {
			const res = await api.markerTypes.create(pid, {
				label: newCatLabel.trim(),
				color: newCatColor,
				require_photo: newCatReqPhoto,
				require_comment: newCatReqComment,
				max_photos: newCatMaxPhotos
			});
			markerTypes = res.marker_types;
			newCatLabel = '';
			successMessage = 'Categoría creada.';
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo crear la categoría.';
		} finally {
			busy = false;
		}
	}

	async function handleDeleteCategory(mtId: string) {
		const pid = session.activeProjectId;
		if (!pid) return;
		busy = true;
		errorMessage = '';
		try {
			const res = await api.markerTypes.remove(pid, mtId);
			confirmDeleteCatId = null;
			successMessage = res.message;
			const mtRes = await api.markerTypes.list(pid);
			markerTypes = mtRes.marker_types;
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo actualizar la categoría.';
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head>
	<title>Mapa y fotos · Territorio</title>
</svelte:head>

{#if !session.activeProject}
	<section class="rounded-xl border border-border bg-surface p-6 text-center">
		<p class="text-base font-semibold text-ink">Selecciona un proyecto activo</p>
		<p class="mt-1 text-sm text-ink-muted">
			Elige un proyecto antes de abrir el mapa de relevamiento.
		</p>
		<a
			href="/proyectos"
			class="touch-target mt-4 inline-flex items-center gap-2 rounded-lg bg-brand px-4 text-sm font-medium text-white"
		>
			Ir a Proyectos
		</a>
	</section>
{:else}
	<div class="space-y-4">
		<header class="flex flex-wrap items-center justify-between gap-2">
			<div>
				<p class="text-xs font-semibold tracking-wide text-brand uppercase">
					{session.activeProject.name}
					{#if linkedSubmissionId}· Encuesta vinculada{/if}
				</p>
				<h1 class="text-xl font-semibold tracking-tight text-ink sm:text-2xl">
					Mapa territorial y fotografías
				</h1>
			</div>

			<div class="flex flex-wrap items-center gap-2">
				<!-- Mobile Mapa / Lista toggle -->
				<div class="flex rounded-lg border border-border bg-surface p-0.5 lg:hidden">
					<button
						type="button"
						onclick={() => (mobileView = 'map')}
						class="touch-target inline-flex items-center gap-1.5 rounded-md px-3 text-xs font-medium {mobileView === 'map'
							? 'bg-brand text-white'
							: 'text-ink-muted'}"
					>
						<MapIcon class="h-3.5 w-3.5" aria-hidden="true" />
						<span>Mapa</span>
					</button>
					<button
						type="button"
						onclick={() => (mobileView = 'list')}
						class="touch-target inline-flex items-center gap-1.5 rounded-md px-3 text-xs font-medium {mobileView === 'list'
							? 'bg-brand text-white'
							: 'text-ink-muted'}"
					>
						<List class="h-3.5 w-3.5" aria-hidden="true" />
						<span>Lista ({features.length})</span>
					</button>
				</div>

				{#if session.isAdmin}
					<button
						type="button"
						onclick={() => {
							desktopTab = 'categories';
							mobileSheetOpen = 'categories';
						}}
						class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 text-xs font-medium text-ink hover:bg-surface-subtle"
					>
						<SlidersHorizontal class="h-3.5 w-3.5" aria-hidden="true" />
						<span>Categorías</span>
					</button>
				{/if}

				{#if session.activeProject.config?.participation_mode !== 'survey_only'}
					<button
						type="button"
						onclick={startNewCapture}
						class="touch-target inline-flex items-center gap-1.5 rounded-lg bg-brand px-3.5 text-xs font-semibold text-white hover:bg-brand-hover"
					>
						<Plus class="h-4 w-4" aria-hidden="true" />
						<span>Añadir punto</span>
					</button>
				{/if}
			</div>
		</header>

		{#if errorMessage}
			<div
				role="alert"
				class="flex items-start gap-2.5 rounded-lg border border-danger-border bg-danger-soft px-4 py-2.5 text-sm text-danger"
			>
				<AlertCircle class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
				<span>{errorMessage}</span>
			</div>
		{/if}

		{#if successMessage}
			<div
				role="status"
				aria-live="polite"
				class="flex items-start gap-2.5 rounded-lg border border-brand-border bg-brand-soft px-4 py-2.5 text-sm text-brand"
			>
				<CheckCircle2 class="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
				<span>{successMessage}</span>
			</div>
		{/if}

		<!-- Category filter bar (neutral surface + color dot + text for WCAG AA contrast) -->
		<div class="flex flex-wrap items-center gap-1.5">
			<button
				type="button"
				onclick={() => {
					filterCategoryId = '';
					refreshFeatures();
				}}
				class="touch-target rounded-full border px-3 text-xs font-medium {filterCategoryId === ''
					? 'border-brand bg-brand-soft text-brand'
					: 'border-border bg-surface text-ink-muted'}"
			>
				Todas ({features.length})
			</button>
			{#each markerTypes as mt (mt.id)}
				<button
					type="button"
					onclick={() => {
						filterCategoryId = filterCategoryId === mt.id ? '' : mt.id;
						refreshFeatures();
					}}
					class="touch-target inline-flex items-center gap-1.5 rounded-full border px-3 text-xs font-medium {filterCategoryId === mt.id
						? 'border-brand bg-brand-soft text-brand'
						: 'border-border bg-surface text-ink'}"
				>
					<span
						class="h-2.5 w-2.5 shrink-0 rounded-full border border-black/20"
						style="background-color: {mt.color}"
						aria-hidden="true"
					></span>
					<span>{mt.label}</span>
				</button>
			{/each}
		</div>

		{#if truncated}
			<div class="rounded-lg border border-accent bg-accent-soft px-3.5 py-2 text-xs text-accent">
				Mostrando los primeros 500 puntos del área visible. Acerca el mapa o filtra por categoría para ver el resto.
			</div>
		{/if}

		<!-- Split desktop / toggle mobile -->
		<div class="grid gap-4 lg:grid-cols-12">
			<!-- Map canvas -->
			<div
				class="relative min-h-[60dvh] overflow-hidden rounded-xl border border-border bg-surface-subtle lg:col-span-7 lg:min-h-[70dvh] {mobileView === 'list'
					? 'hidden lg:block'
					: ''}"
			>
				<div bind:this={mapContainer} class="h-full min-h-[60dvh] w-full lg:min-h-[70dvh]"></div>

				{#if isCaptureMode}
					<!-- Center reticle for accurate mobile/desktop manual or adjusted placement -->
					<div
						class="pointer-events-none absolute inset-0 z-10 flex items-center justify-center"
						aria-hidden="true"
					>
						<div class="flex h-10 w-10 items-center justify-center rounded-full border-2 border-brand bg-white/80 shadow">
							<Crosshair class="h-5 w-5 text-brand" />
						</div>
					</div>

					<div class="absolute bottom-3 left-3 z-10 flex flex-wrap gap-2">
						<button
							type="button"
							onclick={confirmMapCenter}
							class="touch-target rounded-lg bg-brand px-3.5 text-xs font-semibold text-white shadow-md hover:bg-brand-hover"
						>
							Confirmar ubicación del centro
						</button>
						<button
							type="button"
							disabled={gpsLoading}
							onclick={requestGpsFix}
							class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 text-xs font-semibold text-ink shadow-md"
						>
							<Crosshair class="h-3.5 w-3.5 text-brand" aria-hidden="true" />
							<span>{gpsLoading ? 'Buscando GPS…' : 'Usar mi GPS'}</span>
						</button>
					</div>
				{/if}
			</div>

			<!-- Mobile accessible list view -->
			{#if mobileView === 'list'}
				<div class="space-y-2.5 lg:hidden">
					{#if features.length === 0}
						<p class="rounded-xl border border-dashed border-border bg-surface p-6 text-center text-sm text-ink-muted">
							No hay marcadores en esta vista.
						</p>
					{:else}
						{#each features as feat (feat.id)}
							<button
								type="button"
								onclick={() => openFeatureDetail(feat)}
								class="w-full rounded-xl border border-border bg-surface p-4 text-left shadow-xs"
							>
								<div class="flex items-center justify-between gap-2">
									<span class="inline-flex items-center gap-2 text-sm font-semibold text-ink">
										<span
											class="h-3 w-3 rounded-full border border-black/20"
											style="background-color: {feat.properties.category_snapshot.color}"
										></span>
										{feat.properties.category_snapshot.label}
									</span>
									<span class="text-xs text-ink-muted">{feat.properties.submission_status}</span>
								</div>
								{#if feat.properties.comment}
									<p class="mt-1 text-xs text-ink-muted">{feat.properties.comment}</p>
								{/if}
							</button>
						{/each}
					{/if}
				</div>
			{/if}

			<!-- Desktop side panel (and mobile sheet fallback) -->
			<aside
				class="space-y-4 rounded-xl border border-border bg-surface p-4 lg:col-span-5 {mobileSheetOpen === 'none'
					? 'hidden lg:block'
					: 'fixed inset-x-0 bottom-14 z-40 max-h-[78dvh] overflow-y-auto shadow-2xl lg:static lg:max-h-none lg:shadow-none'}"
			>
				<div class="flex items-center justify-between gap-2 border-b border-border pb-2.5">
					<div class="flex gap-1.5">
						<button
							type="button"
							onclick={() => {
								desktopTab = 'list';
								selectedFeature = null;
							}}
							class="touch-target rounded-md px-3 text-xs font-semibold {desktopTab === 'list' && !selectedFeature
								? 'bg-brand-soft text-brand'
								: 'text-ink-muted'}"
						>
							Puntos ({features.length})
						</button>
						<button
							type="button"
							onclick={startNewCapture}
							class="touch-target rounded-md px-3 text-xs font-semibold {desktopTab === 'capture'
								? 'bg-brand-soft text-brand'
								: 'text-ink-muted'}"
						>
							Capturar
						</button>
						{#if session.isAdmin}
							<button
								type="button"
								onclick={() => {
									desktopTab = 'categories';
									selectedFeature = null;
								}}
								class="touch-target rounded-md px-3 text-xs font-semibold {desktopTab === 'categories'
									? 'bg-brand-soft text-brand'
									: 'text-ink-muted'}"
							>
								Categorías
							</button>
						{/if}
					</div>

					<button
						type="button"
						onclick={() => (mobileSheetOpen = 'none')}
						aria-label="Cerrar panel"
						class="touch-target inline-flex items-center justify-center rounded-lg text-ink-muted lg:hidden"
					>
						<X class="h-4 w-4" aria-hidden="true" />
					</button>
				</div>

				{#if desktopTab === 'categories' && session.isAdmin}
					<div class="space-y-4">
						<button
							type="button"
							disabled={busy}
							onclick={seedDefaultCategories}
							class="touch-target inline-flex w-full items-center justify-center gap-2 rounded-lg bg-brand px-4 text-xs font-semibold text-white hover:bg-brand-hover"
						>
							<Sparkles class="h-4 w-4" aria-hidden="true" />
							<span>Cargar 10 categorías Villa Cándida</span>
						</button>

						<form onsubmit={handleCreateCategory} class="space-y-2.5 rounded-lg border border-border bg-canvas p-3">
							<p class="text-xs font-semibold text-ink">Nueva categoría</p>
							<div class="flex gap-2">
								<input
									type="text"
									bind:value={newCatLabel}
									placeholder="Nombre (ej. Bebedero)"
									required
									class="touch-target flex-1 rounded-lg border border-border bg-surface px-3 text-sm"
								/>
								<input
									type="color"
									bind:value={newCatColor}
									aria-label="Color"
									class="touch-target w-12 rounded-lg border border-border bg-surface p-1"
								/>
							</div>
							<div class="flex flex-wrap gap-3 text-xs text-ink">
								<label class="flex items-center gap-1.5">
									<input type="checkbox" bind:checked={newCatReqPhoto} />
									<span>Exigir foto</span>
								</label>
								<label class="flex items-center gap-1.5">
									<input type="checkbox" bind:checked={newCatReqComment} />
									<span>Exigir comentario</span>
								</label>
							</div>
							<button
								type="submit"
								disabled={busy}
								class="touch-target w-full rounded-lg border border-brand bg-brand-soft text-xs font-semibold text-brand"
							>
								Crear categoría
							</button>
						</form>

						<ul class="divide-y divide-border rounded-lg border border-border">
							{#each markerTypes as mt (mt.id)}
								<li class="flex items-center justify-between gap-2 px-3 py-2 text-xs">
									<div class="flex items-center gap-2">
										<span
											class="h-3 w-3 rounded-full border border-black/20"
											style="background-color: {mt.color}"
										></span>
										<span class="font-medium text-ink">
											{mt.label}
											{#if !mt.active}<span class="text-danger">(inactiva)</span>{/if}
										</span>
										<span class="text-ink-muted">({mt.feature_count})</span>
									</div>
									{#if confirmDeleteCatId === mt.id}
										<div class="flex gap-1">
											<button
												type="button"
												onclick={() => handleDeleteCategory(mt.id)}
												class="rounded bg-danger px-2 py-1 text-white"
											>
												Confirmar
											</button>
											<button
												type="button"
												onclick={() => (confirmDeleteCatId = null)}
												class="rounded border border-border px-2 py-1"
											>
												No
											</button>
										</div>
									{:else}
										<button
											type="button"
											onclick={() => (confirmDeleteCatId = mt.id)}
											aria-label="Eliminar o desactivar categoría"
											class="rounded p-1.5 text-danger hover:bg-danger-soft"
										>
											<Trash2 class="h-3.5 w-3.5" aria-hidden="true" />
										</button>
									{/if}
								</li>
							{/each}
						</ul>
					</div>
				{:else if selectedFeature && desktopTab !== 'capture'}
					<!-- Detalle de punto seleccionado -->
					{@const props = selectedFeature.properties}
					<div class="space-y-3">
						<div class="flex items-center justify-between gap-2">
							<span class="inline-flex items-center gap-2 text-base font-semibold text-ink">
								<span
									class="h-3.5 w-3.5 rounded-full border border-black/20"
									style="background-color: {props.category_snapshot.color}"
								></span>
								{props.category_snapshot.label}
							</span>
							<span class="rounded-full border border-border bg-canvas px-2.5 py-0.5 text-xs">
								{props.submission_status}
							</span>
						</div>

						<p class="text-xs text-ink-muted">
							Método: <strong>{props.capture_method}</strong>
							{#if props.accuracy_m !== null}· ±{props.accuracy_m} m{/if}
							· Facilitador: {props.facilitator_name} · {formatDate(props.updated_at)}
						</p>
						<p class="font-mono text-xs text-ink-muted">
							{selectedFeature.geometry.coordinates[1].toFixed(6)},
							{selectedFeature.geometry.coordinates[0].toFixed(6)}
						</p>

						{#if props.comment}
							<p class="rounded-lg border border-border bg-canvas p-3 text-sm text-ink">
								{props.comment}
							</p>
						{/if}

						{#if activeFeaturePhotos.length > 0}
							<div class="grid grid-cols-3 gap-2">
								{#each activeFeaturePhotos as ph (ph.id)}
									<div class="group relative aspect-square overflow-hidden rounded-lg border border-border bg-canvas">
										<a href={ph.url} target="_blank" rel="noopener noreferrer">
											<img
												src={ph.thumb_url}
												alt="Evidencia del punto"
												loading="lazy"
												class="h-full w-full object-cover"
											/>
										</a>
										{#if props.submission_status === 'draft' || session.isAdmin}
											<button
												type="button"
												onclick={() => handleDeletePhoto(ph.id)}
												aria-label="Eliminar foto"
												class="absolute top-1 right-1 rounded-md bg-black/70 p-1 text-white"
											>
												<Trash2 class="h-3.5 w-3.5" aria-hidden="true" />
											</button>
										{/if}
									</div>
								{/each}
							</div>
						{/if}

						{#if props.submission_status === 'draft'}
							<div class="flex flex-wrap gap-2 border-t border-border pt-3">
								<button
									type="button"
									onclick={() => (desktopTab = 'capture')}
									class="touch-target inline-flex items-center gap-1.5 rounded-lg border border-border bg-canvas px-3 text-xs font-semibold text-ink"
								>
									<Pencil class="h-3.5 w-3.5" aria-hidden="true" />
									<span>Editar / Fotos</span>
								</button>
								<button
									type="button"
									disabled={busy}
									onclick={finalizeMapSubmission}
									class="touch-target inline-flex items-center gap-1.5 rounded-lg bg-brand px-3.5 text-xs font-semibold text-white"
								>
									<CheckCircle2 class="h-3.5 w-3.5" aria-hidden="true" />
									<span>Finalizar relevamiento</span>
								</button>
								{#if confirmDeleteFeature}
									<button
										type="button"
										onclick={handleDeleteFeature}
										class="touch-target rounded-lg bg-danger px-3 text-xs font-semibold text-white"
									>
										Confirmar borrado
									</button>
								{:else}
									<button
										type="button"
										onclick={() => (confirmDeleteFeature = true)}
										class="touch-target rounded-lg border border-danger-border bg-danger-soft px-3 text-xs font-medium text-danger"
									>
										Eliminar
									</button>
								{/if}
							</div>
						{:else if session.isAdmin}
							<form onsubmit={handleAdminEditFeature} class="space-y-2.5 border-t border-border pt-3">
								<p class="text-xs font-semibold text-brand uppercase">Corrección administrativa</p>
								<textarea
									rows="2"
									bind:value={captureComment}
									placeholder="Comentario"
									class="w-full rounded-lg border border-border bg-canvas p-2.5 text-sm"
								></textarea>
								<input
									type="text"
									bind:value={adminFeatureReason}
									required
									minlength="5"
									placeholder="Motivo obligatorio (mín. 5 caracteres)"
									class="touch-target w-full rounded-lg border border-border bg-canvas px-3 text-sm"
								/>
								<button
									type="submit"
									disabled={busy}
									class="touch-target w-full rounded-lg bg-brand text-xs font-semibold text-white"
								>
									Guardar corrección auditada
								</button>
							</form>
						{/if}
					</div>
				{:else if desktopTab === 'capture' || mobileSheetOpen === 'capture'}
					<!-- Formulario de captura / edición -->
					<form onsubmit={saveCapturedFeature} class="space-y-3.5">
						<div class="rounded-lg border border-border bg-canvas p-3 text-xs text-ink-muted">
							<p class="font-medium text-ink">
								Coordenadas: {captureLat.toFixed(6)}, {captureLon.toFixed(6)}
							</p>
							<p class="mt-0.5">
								Origen: <strong>{captureMethod}</strong>
								{#if captureAccuracy !== null}· precisión ±{captureAccuracy} m{/if}
							</p>
						</div>

						{#if activeCategories.length === 0}
							<p class="rounded-lg border border-dashed border-border p-3 text-xs text-ink-muted">
								No hay categorías activas. Un administrador debe crearlas o cargar las 10 categorías base.
							</p>
						{:else}
							<div>
								<p class="mb-1.5 text-xs font-semibold text-ink">Categoría</p>
								<div class="grid grid-cols-2 gap-1.5">
									{#each activeCategories as mt (mt.id)}
										<button
											type="button"
											onclick={() => (captureMarkerTypeId = mt.id)}
											class="touch-target flex items-center gap-2 rounded-lg border px-2.5 text-left text-xs font-medium {captureMarkerTypeId === mt.id
												? 'border-brand bg-brand-soft text-brand'
												: 'border-border bg-canvas text-ink'}"
										>
											<span
												class="h-3 w-3 shrink-0 rounded-full border border-black/20"
												style="background-color: {mt.color}"
											></span>
											<span class="truncate">{mt.label}</span>
										</button>
									{/each}
								</div>
							</div>

							<div>
								<label for="feat-comment" class="mb-1 block text-xs font-semibold text-ink">
									Comentario
								</label>
								<textarea
									id="feat-comment"
									rows="2"
									bind:value={captureComment}
									maxlength="1000"
									placeholder="Descripción o propuesta en este punto…"
									class="w-full rounded-lg border border-border bg-canvas p-2.5 text-sm"
								></textarea>
							</div>

							<div>
								<label class="touch-target flex cursor-pointer items-center justify-center gap-2 rounded-lg border border-dashed border-brand bg-brand-soft/40 px-3 text-xs font-semibold text-brand">
									<Camera class="h-4 w-4" aria-hidden="true" />
									<span>Adjuntar fotografías ({activeFeaturePhotos.length + pendingPhotos.length})</span>
									<input
										type="file"
										accept="image/jpeg,image/png,image/webp"
										multiple
										onchange={handlePhotoSelect}
										class="sr-only"
									/>
								</label>
								{#if pendingPhotos.length > 0}
									<p class="mt-1 text-xs text-ink-muted">
										{pendingPhotos.length} foto(s) lista(s) para subir al guardar.
									</p>
								{/if}
							</div>

							<button
								type="submit"
								disabled={busy || !captureMarkerTypeId}
								class="touch-target w-full rounded-lg bg-brand text-sm font-semibold text-white hover:bg-brand-hover disabled:opacity-50"
							>
								{busy ? 'Guardando…' : 'Guardar punto'}
							</button>
						{/if}
					</form>
				{:else}
					<!-- Lista lateral escritorio -->
					{#if loading}
						<p class="text-sm text-ink-muted">Cargando puntos…</p>
					{:else if features.length === 0}
						<p class="rounded-lg border border-dashed border-border p-4 text-center text-xs text-ink-muted">
							No hay puntos registrados en el área visible.
						</p>
					{:else}
						<div class="max-h-[55dvh] space-y-2 overflow-y-auto pr-1">
							{#each features as feat (feat.id)}
								<button
									type="button"
									onclick={() => openFeatureDetail(feat)}
									class="w-full rounded-lg border border-border bg-canvas p-3 text-left transition hover:border-brand"
								>
									<div class="flex items-center justify-between gap-2">
										<span class="inline-flex items-center gap-2 text-xs font-semibold text-ink">
											<MapPin class="h-3.5 w-3.5 text-brand" aria-hidden="true" />
											{feat.properties.category_snapshot.label}
										</span>
										<span class="text-[11px] text-ink-muted">
											{feat.properties.photos.length} foto(s)
										</span>
									</div>
									{#if feat.properties.comment}
										<p class="mt-1 truncate text-xs text-ink-muted">{feat.properties.comment}</p>
									{/if}
								</button>
							{/each}
						</div>
					{/if}
				{/if}
			</aside>
		</div>
	</div>
{/if}
