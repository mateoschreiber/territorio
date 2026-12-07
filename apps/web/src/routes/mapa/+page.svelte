<script lang="ts">
	import { goto } from '$app/navigation';
	import { onDestroy, onMount } from 'svelte';
	import { page } from '$app/state';
	import {
		MapPin,
		Crosshair,
		List,
		Map as MapIcon,
		Plus,
		Minus,
		Camera,
		Image as ImageIcon,
		Trash2,
		X,
		CheckCircle2,
		AlertCircle,
		Pencil,
		SlidersHorizontal,
		Search,
		LocateFixed,
		ArrowRight,
		ClipboardList,
		Layers,
		MoreHorizontal
	} from '@lucide/svelte';
	import { api, ApiClientError } from '$lib/api';
	import { session } from '$lib/session.svelte';
	import ModalDialog from '$lib/components/ModalDialog.svelte';
	import { prepareImageForUpload } from '$lib/image-upload';
	import {
		BASEMAPS,
		DEFAULT_MAP_CENTER,
		DEFAULT_MAP_ZOOM,
		captureMethodLabel,
		formatDateTime,
		submissionBadgeClass,
		submissionDisplayName,
		submissionStatusLabel,
		type BasemapId
	} from '$lib/format';
	import type {
		CaptureMethod,
		GeoFeature,
		MarkerTypeDto,
		SubmissionDetailResponse,
		SubmissionListItemDto,
		SubmissionStatus
	} from '$lib/types';

	type MapLibreModule = typeof import('maplibre-gl');
	type MapInstance = import('maplibre-gl').Map;

	let linkedSubmissionId = $derived(page.url.searchParams.get('submission') ?? '');

	let mapContainer = $state<HTMLDivElement | null>(null);
	let mapReady = $state(false);
	let mapInstance: MapInstance | null = null;
	let maplibreRef: MapLibreModule | null = null;

	let viewMode = $state<'map' | 'list'>('map');
	let activeBasemap = $state<BasemapId>('vibrant');
	let vectorFallbackTriggered = false;
	let placingPin = $state(false);
	let panelMode = $state<'none' | 'detail' | 'capture'>('none');
	let isDesktop = $state(false);
	let mqCleanup: (() => void) | null = null;
	let filtersModalOpen = $state(false);
	let activeSubSheetOpen = $state(false);
	let basemapMenuOpen = $state(false);
	let categoriesModalOpen = $state(false);
	let pickSubmissionModalOpen = $state(false);
	let quickSubLabel = $state('');
	let confirmFinalizeActive = $state(false);
	let lightboxPhoto = $state<{ url: string; label: string } | null>(null);

	let markerTypes = $state<MarkerTypeDto[]>([]);
	let projectSubmissions = $state<SubmissionListItemDto[]>([]);
	let activeSubmission = $state<SubmissionDetailResponse['submission'] | null>(null);
	let activeSubmissionFeatureCount = $state(0);
	let features = $state<GeoFeature[]>([]);
	let truncated = $state(false);
	let filterCategoryId = $state('');
	let filterSubmissionId = $state('');
	let filterStatus = $state<SubmissionStatus | ''>('');
	let searchQuery = $state('');

	let selectedFeature = $state<GeoFeature | null>(null);
	let loading = $state(false);
	let busy = $state(false);
	let errorMessage = $state('');
	let successMessage = $state('');

	// Live map center readout
	let viewCenterLon = $state(DEFAULT_MAP_CENTER[0]);
	let viewCenterLat = $state(DEFAULT_MAP_CENTER[1]);

	// Capture / edit form state
	let editingMode = $state<'create' | 'edit_draft' | 'admin_edit'>('create');
	let captureFeatureId = $state('');
	let captureSubmissionId = $state<string | null>(null);
	let captureRevision = $state<number | null>(null);
	let captureMarkerTypeId = $state('');
	let captureComment = $state('');
	let captureMethod = $state<CaptureMethod>('manual');
	let captureAccuracy = $state<number | null>(null);
	let captureOriginalFix = $state<[number, number] | null>(null);
	let captureLon = $state(DEFAULT_MAP_CENTER[0]);
	let captureLat = $state(DEFAULT_MAP_CENTER[1]);
	let gpsLoading = $state(false);
	let pendingPhotos = $state<Array<{ file: File; previewUrl: string }>>([]);
	let activeFeaturePhotos = $state<GeoFeature['properties']['photos']>([]);
	let confirmDeleteFeature = $state(false);
	let confirmDeleteCatId = $state<string | null>(null);

	// Admin edit on finalized feature
	let adminFeatureReason = $state('');
	let publishedFormVersionId = $state<string | null>(null);

	// Category form (Admin)
	let newCatLabel = $state('');
	let newCatColor = $state('#1F5C45');
	let newCatReqPhoto = $state(false);
	let newCatReqComment = $state(false);
	let newCatMaxPhotos = $state(5);

	let moveDebounce: ReturnType<typeof setTimeout> | null = null;
	let lastProjectId: string | null = null;
	let lastLinkedSubmissionParam = '';
	let fetchSeq = 0;

	const activeCategories = $derived(markerTypes.filter((m) => m.active));

	const draftSubmissionsForUser = $derived(
		projectSubmissions.filter(
			(s) => s.status === 'draft' && (session.isAdmin || s.facilitator_id === session.user?.id)
		)
	);

	const activeFilterCount = $derived(
		(filterCategoryId ? 1 : 0) + (filterSubmissionId ? 1 : 0) + (filterStatus ? 1 : 0)
	);

	const filteredSubmissionName = $derived.by(() => {
		if (!filterSubmissionId) return '';
		const match = projectSubmissions.find((s) => s.id === filterSubmissionId);
		if (match) return submissionDisplayName(match.code, match.label);
		if (activeSubmission?.id === filterSubmissionId) {
			return submissionDisplayName(activeSubmission.code, activeSubmission.label);
		}
		return 'Relevamiento';
	});

	const visibleFeatures = $derived.by(() => {
		const q = searchQuery.trim().toLowerCase();
		return features.filter((f) => {
			if (filterSubmissionId && f.properties.submission_id !== filterSubmissionId) return false;
			if (filterCategoryId && f.properties.marker_type_id !== filterCategoryId) return false;
			if (filterStatus && f.properties.submission_status !== filterStatus) return false;
			if (!q) return true;
			const cat = f.properties.category_snapshot?.label?.toLowerCase() ?? '';
			const comment = f.properties.comment?.toLowerCase() ?? '';
			const author = f.properties.facilitator_name?.toLowerCase() ?? '';
			const relCode = f.properties.submission_code?.toLowerCase() ?? '';
			const relLabel = f.properties.submission_label?.toLowerCase() ?? '';
			return (
				cat.includes(q) ||
				comment.includes(q) ||
				author.includes(q) ||
				relCode.includes(q) ||
				relLabel.includes(q)
			);
		});
	});

	const categoryCounts = $derived.by(() => {
		const counts = new Map<string, number>();
		for (const f of visibleFeatures) {
			const id = f.properties.marker_type_id;
			counts.set(id, (counts.get(id) ?? 0) + 1);
		}
		return counts;
	});

	function getProjectCenterAndZoom(): { center: [number, number]; zoom: number } {
		const cfgMap = session.activeProject?.config?.map;
		return {
			center: cfgMap?.center ?? DEFAULT_MAP_CENTER,
			zoom: cfgMap?.zoom ?? DEFAULT_MAP_ZOOM
		};
	}

	onMount(async () => {
		const mq = window.matchMedia('(min-width: 1024px)');
		isDesktop = mq.matches;
		const onMq = (e: MediaQueryListEvent) => {
			isDesktop = e.matches;
		};
		mq.addEventListener('change', onMq);
		mqCleanup = () => mq.removeEventListener('change', onMq);

		const cfgMap = session.activeProject?.config?.map;
		if (cfgMap?.basemap === 'streets' || cfgMap?.basemap === 'satellite' || cfgMap?.basemap === 'vibrant') {
			activeBasemap = cfgMap.basemap;
		} else if (cfgMap?.tile_url) {
			activeBasemap = 'streets';
		} else {
			activeBasemap = 'vibrant';
		}
		const pid = session.activeProjectId;
		if (pid) {
			lastProjectId = pid;
			await loadProjectMapData(pid);
		}
		await initMap();
	});

	onDestroy(() => {
		mqCleanup?.();
		if (moveDebounce) clearTimeout(moveDebounce);
		clearPendingPhotos();
		mapInstance?.remove();
		mapInstance = null;
	});

	function clearPendingPhotos() {
		for (const item of pendingPhotos) {
			URL.revokeObjectURL(item.previewUrl);
		}
		pendingPhotos = [];
	}

	function removePendingPhoto(idx: number) {
		const item = pendingPhotos[idx];
		if (item) URL.revokeObjectURL(item.previewUrl);
		pendingPhotos = pendingPhotos.filter((_, i) => i !== idx);
	}

	$effect(() => {
		const pid = session.activeProjectId;
		if (pid && pid !== lastProjectId) {
			lastProjectId = pid;
			lastLinkedSubmissionParam = linkedSubmissionId;
			selectedFeature = null;
			panelMode = 'none';
			placingPin = false;
			filterSubmissionId = '';
			filterCategoryId = '';
			filterStatus = '';
			activeSubmission = null;
			activeSubmissionFeatureCount = 0;
			confirmFinalizeActive = false;
			clearPendingPhotos();
			loadProjectMapData(pid).then(() => {
				const { center, zoom } = getProjectCenterAndZoom();
				viewCenterLon = center[0];
				viewCenterLat = center[1];
				if (mapInstance && !filterSubmissionId) {
					mapInstance.jumpTo({ center, zoom });
				}
				refreshFeatures({ fitToResults: Boolean(filterSubmissionId) });
			});
		}
	});

	$effect(() => {
		const pid = session.activeProjectId;
		const linked = linkedSubmissionId;
		if (!pid || pid !== lastProjectId) return;
		if (linked !== lastLinkedSubmissionParam) {
			lastLinkedSubmissionParam = linked;
			if (linked) {
				filterSubmissionId = linked;
				loadActiveSubmissionContext(pid, linked).then(() => {
					refreshFeatures({ fitToResults: true });
				});
			}
		}
	});

	$effect(() => {
		const ready = mapReady;
		const list = visibleFeatures;
		if (!ready || !mapInstance) return;
		syncSourceData(list);
	});

	$effect(() => {
		const ready = mapReady;
		const selectedId = selectedFeature?.id ?? '';
		const selectedSubId = selectedFeature?.properties.submission_id ?? '';
		if (!ready || !mapInstance) return;
		if (mapInstance.getLayer('same-submission-ring')) {
			mapInstance.setFilter('same-submission-ring', [
				'all',
				['!', ['has', 'point_count']],
				['==', ['get', 'submissionId'], selectedSubId]
			]);
		}
		if (mapInstance.getLayer('selected-point-ring')) {
			mapInstance.setFilter('selected-point-ring', [
				'all',
				['!', ['has', 'point_count']],
				['==', ['get', 'id'], selectedId]
			]);
		}
	});

	function buildMapStyle(id: BasemapId): string | import('maplibre-gl').StyleSpecification {
		if (id === 'vibrant' && BASEMAPS.vibrant.styleUrl) {
			return BASEMAPS.vibrant.styleUrl;
		}
		const cfgMap = session.activeProject?.config?.map;
		const isSatellite = id === 'satellite';
		const tileUrl = isSatellite
			? (BASEMAPS.satellite.tileUrl ?? '')
			: (cfgMap?.tile_url ?? BASEMAPS.streets.tileUrl ?? '');
		const attribution = isSatellite
			? BASEMAPS.satellite.attribution
			: (cfgMap?.attribution ?? BASEMAPS.streets.attribution);

		return {
			version: 8,
			sources: {
				'raster-base': {
					type: 'raster',
					tiles: [tileUrl],
					tileSize: 256,
					attribution
				}
			},
			layers: [
				{
					id: 'raster-base-layer',
					type: 'raster',
					source: 'raster-base'
				}
			]
		};
	}

	function attachFeatureLayers(map: MapInstance) {
		if (map.getSource('territorio-features')) return;

		map.addSource('territorio-features', {
			type: 'geojson',
			data: toGeoJsonCollection(visibleFeatures),
			cluster: true,
			clusterMaxZoom: 15,
			clusterRadius: 48
		});

		map.addLayer({
			id: 'clusters-halo',
			type: 'circle',
			source: 'territorio-features',
			filter: ['has', 'point_count'],
			paint: {
				'circle-color': 'rgba(31, 92, 69, 0.24)',
				'circle-radius': ['step', ['get', 'point_count'], 24, 25, 30, 100, 36]
			}
		});

		map.addLayer({
			id: 'clusters',
			type: 'circle',
			source: 'territorio-features',
			filter: ['has', 'point_count'],
			paint: {
				'circle-color': '#1F5C45',
				'circle-radius': ['step', ['get', 'point_count'], 17, 25, 22, 100, 27],
				'circle-stroke-width': 2.5,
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
			id: 'same-submission-ring',
			type: 'circle',
			source: 'territorio-features',
			filter: [
				'all',
				['!', ['has', 'point_count']],
				['==', ['get', 'submissionId'], selectedFeature?.properties.submission_id ?? '']
			],
			paint: {
				'circle-color': 'rgba(201, 100, 36, 0.14)',
				'circle-radius': 15,
				'circle-stroke-width': 1.5,
				'circle-stroke-color': '#C96424'
			}
		});

		map.addLayer({
			id: 'selected-point-ring',
			type: 'circle',
			source: 'territorio-features',
			filter: [
				'all',
				['!', ['has', 'point_count']],
				['==', ['get', 'id'], selectedFeature?.id ?? '']
			],
			paint: {
				'circle-color': 'rgba(31, 92, 69, 0.24)',
				'circle-radius': 17,
				'circle-stroke-width': 2,
				'circle-stroke-color': '#1F5C45'
			}
		});

		map.addLayer({
			id: 'unclustered-point',
			type: 'circle',
			source: 'territorio-features',
			filter: ['!', ['has', 'point_count']],
			paint: {
				'circle-color': ['coalesce', ['get', 'markerColor'], '#1F5C45'],
				'circle-radius': 9.5,
				'circle-stroke-width': 2.5,
				'circle-stroke-color': '#FFFFFF'
			}
		});
	}

	async function initMap() {
		if (!mapContainer) return;
		const mod = await import('maplibre-gl');
		await import('maplibre-gl/dist/maplibre-gl.css');
		maplibreRef = mod.default as unknown as MapLibreModule;

		const { center, zoom } = getProjectCenterAndZoom();

		viewCenterLon = center[0];
		viewCenterLat = center[1];
		captureLon = center[0];
		captureLat = center[1];

		const map = new maplibreRef.Map({
			container: mapContainer,
			center,
			zoom,
			attributionControl: false,
			style: buildMapStyle(activeBasemap)
		});
		mapInstance = map;

		map.addControl(new maplibreRef.AttributionControl({ compact: true }), 'bottom-right');
		map.addControl(new maplibreRef.ScaleControl({ maxWidth: 100, unit: 'metric' }), 'bottom-left');

		map.on('style.load', () => {
			attachFeatureLayers(map);
			mapReady = true;
			syncSourceData();
			refreshFeatures();
		});

		map.on('error', () => {
			if (activeBasemap === 'vibrant' && !vectorFallbackTriggered && !mapReady) {
				vectorFallbackTriggered = true;
				activeBasemap = 'streets';
				map.setStyle(buildMapStyle('streets'));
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
			if (placingPin) return;
			const id = e.features?.[0]?.properties?.id;
			const match = visibleFeatures.find((f) => f.id === id);
			if (match) openFeatureDetail(match);
		});

		map.on('click', (e) => {
			if (placingPin || panelMode === 'capture' || !selectedFeature) return;
			const layers = ['clusters', 'unclustered-point'].filter((id) => Boolean(map.getLayer(id)));
			const hits = layers.length > 0 ? map.queryRenderedFeatures(e.point, { layers }) : [];
			if (hits.length === 0) {
				closeInspector();
			}
		});

		for (const layerId of ['clusters', 'unclustered-point']) {
			map.on('mouseenter', layerId, () => {
				map.getCanvas().style.cursor = 'pointer';
			});
			map.on('mouseleave', layerId, () => {
				map.getCanvas().style.cursor = '';
			});
		}

		map.on('move', () => {
			const c = map.getCenter();
			viewCenterLon = Number(c.lng.toFixed(5));
			viewCenterLat = Number(c.lat.toFixed(5));
		});

		map.on('moveend', () => {
			const c = map.getCenter();
			if (placingPin) {
				updateCaptureCenter(c.lng, c.lat);
			}
			if (moveDebounce) clearTimeout(moveDebounce);
			moveDebounce = setTimeout(() => {
				refreshFeatures();
			}, 350);
		});
	}

	function setBasemap(next: BasemapId) {
		if (activeBasemap === next) return;
		activeBasemap = next;
		if (!mapInstance) return;
		mapReady = false;
		mapInstance.setStyle(buildMapStyle(next));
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
					submissionId: f.properties.submission_id,
					submissionCode: f.properties.submission_code,
					markerColor: f.properties.category_snapshot?.color ?? '#1F5C45',
					label: f.properties.category_snapshot?.label ?? ''
				}
			}))
		};
	}

	function syncSourceData(list: GeoFeature[] = visibleFeatures) {
		if (!mapInstance || !mapReady) return;
		const src = mapInstance.getSource('territorio-features') as
			| import('maplibre-gl').GeoJSONSource
			| undefined;
		src?.setData(toGeoJsonCollection(list));
	}

	async function loadProjectMapData(projectId: string) {
		loading = true;
		errorMessage = '';
		try {
			const [mtRes, subsRes, formsRes] = await Promise.all([
				api.markerTypes.list(projectId),
				api.submissions.list(projectId, '', 100, 0),
				api.forms.list(projectId)
			]);
			markerTypes = mtRes.marker_types;
			projectSubmissions = subsRes.submissions;
			publishedFormVersionId =
				formsRes.forms.find((f) => f.published_version !== null)?.published_version?.id ?? null;

			if (!captureMarkerTypeId && activeCategories.length > 0) {
				captureMarkerTypeId = activeCategories[0].id;
			}

			const targetSubId = linkedSubmissionId || session.activeSubmissionId || '';
			if (targetSubId) {
				await loadActiveSubmissionContext(projectId, targetSubId);
				if (linkedSubmissionId || activeSubmission) {
					filterSubmissionId = targetSubId;
				}
			} else {
				activeSubmission = null;
				activeSubmissionFeatureCount = 0;
			}

			await refreshFeatures({ fitToResults: Boolean(filterSubmissionId) });
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'Error cargando mapa.';
		} finally {
			loading = false;
		}
	}

	async function loadActiveSubmissionContext(projectId: string, subId: string) {
		try {
			const detail = await api.submissions.get(projectId, subId);
			activeSubmissionFeatureCount = detail.feature_count;
			if (detail.submission.status === 'draft') {
				activeSubmission = detail.submission;
				session.setActiveSubmission(detail.submission.id);
			} else {
				activeSubmission = null;
				if (session.activeSubmissionId === subId) {
					session.setActiveSubmission(null);
				}
			}
		} catch {
			activeSubmission = null;
			activeSubmissionFeatureCount = 0;
			if (session.activeSubmissionId === subId) {
				session.setActiveSubmission(null);
			}
		}
	}

	function fitMapToFeatures(list: GeoFeature[]) {
		if (!mapInstance || list.length === 0) return;
		if (list.length === 1) {
			mapInstance.easeTo({
				center: list[0].geometry.coordinates,
				zoom: Math.max(mapInstance.getZoom(), 16)
			});
			return;
		}
		let minLon = Infinity;
		let minLat = Infinity;
		let maxLon = -Infinity;
		let maxLat = -Infinity;
		for (const f of list) {
			const [lon, lat] = f.geometry.coordinates;
			if (lon < minLon) minLon = lon;
			if (lat < minLat) minLat = lat;
			if (lon > maxLon) maxLon = lon;
			if (lat > maxLat) maxLat = lat;
		}
		mapInstance.fitBounds(
			[
				[minLon, minLat],
				[maxLon, maxLat]
			],
			{ padding: 64, maxZoom: 17, duration: 500 }
		);
	}

	async function refreshFeatures(options?: { fitToResults?: boolean }) {
		const pid = session.activeProjectId;
		if (!pid) return;
		const seq = ++fetchSeq;
		let bbox: string | undefined;
		if (mapInstance && mapReady && viewMode === 'map' && !filterSubmissionId) {
			const b = mapInstance.getBounds();
			bbox = `${b.getWest().toFixed(6)},${b.getSouth().toFixed(6)},${b.getEast().toFixed(6)},${b.getNorth().toFixed(6)}`;
		}
		try {
			const res = await api.features.list(pid, {
				bbox,
				category: filterCategoryId || undefined,
				submission_id: filterSubmissionId || undefined,
				status: filterStatus || undefined,
				limit: 500
			});
			if (seq !== fetchSeq) return;
			features = res.features;
			truncated = res.truncated;
			if (options?.fitToResults && res.features.length > 0) {
				fitMapToFeatures(res.features);
			}
		} catch (err) {
			if (seq !== fetchSeq) return;
			errorMessage = err instanceof ApiClientError ? err.message : 'Error cargando marcadores.';
		}
	}

	function updateCaptureCenter(lon: number, lat: number) {
		const nextLon = Number(lon.toFixed(6));
		const nextLat = Number(lat.toFixed(6));
		if (captureMethod === 'gps') {
			const baseFix: [number, number] = captureOriginalFix ?? [captureLon, captureLat];
			const moved =
				Math.abs(nextLon - baseFix[0]) > 0.00002 ||
				Math.abs(nextLat - baseFix[1]) > 0.00002;
			if (moved) {
				captureOriginalFix = baseFix;
				captureMethod = 'gps_adjusted';
			}
		}
		captureLon = nextLon;
		captureLat = nextLat;
	}

	function beginPinPlacementForSubmission(subId: string) {
		errorMessage = '';
		successMessage = '';
		selectedFeature = null;
		viewMode = 'map';
		editingMode = 'create';
		captureFeatureId = crypto.randomUUID();
		captureSubmissionId = subId;
		captureRevision = null;
		captureMarkerTypeId = activeCategories[0]?.id ?? '';
		captureComment = '';
		captureMethod = 'manual';
		captureAccuracy = null;
		captureOriginalFix = null;
		adminFeatureReason = '';
		clearPendingPhotos();
		activeFeaturePhotos = [];
		if (mapInstance) {
			const c = mapInstance.getCenter();
			captureLon = Number(c.lng.toFixed(6));
			captureLat = Number(c.lat.toFixed(6));
		}
		panelMode = 'none';
		placingPin = true;
	}

	function startNewCapture() {
		if (activeSubmission && activeSubmission.status === 'draft') {
			beginPinPlacementForSubmission(activeSubmission.id);
			return;
		}
		quickSubLabel = '';
		pickSubmissionModalOpen = true;
	}

	async function createAndStartCapture(event: SubmitEvent) {
		event.preventDefault();
		const pid = session.activeProjectId;
		if (!pid || busy) return;
		busy = true;
		errorMessage = '';
		try {
			const detail = await api.submissions.create(pid, {
				label: quickSubLabel.trim() || undefined,
				form_version_id: publishedFormVersionId ?? undefined
			});
			activeSubmission = detail.submission;
			activeSubmissionFeatureCount = detail.feature_count;
			filterSubmissionId = detail.submission.id;
			session.setActiveSubmission(detail.submission.id);
			const subsRes = await api.submissions.list(pid, '', 100, 0);
			projectSubmissions = subsRes.submissions;
			pickSubmissionModalOpen = false;
			quickSubLabel = '';
			await refreshFeatures();
			beginPinPlacementForSubmission(detail.submission.id);
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo iniciar el relevamiento.';
		} finally {
			busy = false;
		}
	}

	async function selectExistingDraftAndCapture(sub: SubmissionListItemDto) {
		const pid = session.activeProjectId;
		if (!pid) return;
		pickSubmissionModalOpen = false;
		filterSubmissionId = sub.id;
		await loadActiveSubmissionContext(pid, sub.id);
		await refreshFeatures({ fitToResults: true });
		beginPinPlacementForSubmission(sub.id);
	}

	async function clearActiveSubmission() {
		activeSubSheetOpen = false;
		activeSubmission = null;
		activeSubmissionFeatureCount = 0;
		confirmFinalizeActive = false;
		filterSubmissionId = '';
		session.setActiveSubmission(null);
		if (linkedSubmissionId) {
			await goto('/mapa', { replaceState: true, noScroll: true });
		}
		await refreshFeatures();
	}

	async function finalizeActiveSubmission() {
		const pid = session.activeProjectId;
		if (!pid || !activeSubmission) return;
		busy = true;
		errorMessage = '';
		try {
			const latest = await api.submissions.get(pid, activeSubmission.id);
			await api.submissions.finalize(pid, latest.submission.id, latest.submission.revision);
			const code = submissionDisplayName(latest.submission.code, latest.submission.label);
			successMessage = `${code} finalizado correctamente.`;
			confirmFinalizeActive = false;
			activeSubSheetOpen = false;
			activeSubmission = null;
			activeSubmissionFeatureCount = 0;
			filterSubmissionId = '';
			session.setActiveSubmission(null);
			if (linkedSubmissionId) {
				await goto('/mapa', { replaceState: true, noScroll: true });
			}
			const subsRes = await api.submissions.list(pid, '', 100, 0);
			projectSubmissions = subsRes.submissions;
			await refreshFeatures();
			closeInspector();
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo finalizar el relevamiento.';
		} finally {
			busy = false;
		}
	}

	function confirmPinPlacement() {
		if (mapInstance) {
			const c = mapInstance.getCenter();
			updateCaptureCenter(c.lng, c.lat);
		}
		placingPin = false;
		panelMode = 'capture';
	}

	function cancelPinPlacement() {
		placingPin = false;
	}

	function openFeatureDetail(f: GeoFeature) {
		selectedFeature = f;
		placingPin = false;
		editingMode = f.properties.submission_status === 'draft' ? 'edit_draft' : 'admin_edit';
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
		clearPendingPhotos();
		confirmDeleteFeature = false;
		adminFeatureReason = '';
		viewMode = 'map';
		panelMode = 'detail';
		mapInstance?.easeTo({
			center: f.geometry.coordinates,
			zoom: Math.max(mapInstance.getZoom(), 16)
		});
	}

	function startEditingSelectedFeature(mode: 'edit_draft' | 'admin_edit') {
		editingMode = mode;
		adminFeatureReason = '';
		panelMode = 'capture';
	}

	function closeInspector() {
		panelMode = 'none';
		selectedFeature = null;
	}

	function centerOnProject() {
		const { center, zoom } = getProjectCenterAndZoom();
		mapInstance?.easeTo({ center, zoom });
	}

	function requestGpsFix(forCapture: boolean) {
		if (!('geolocation' in navigator)) {
			errorMessage = 'Este dispositivo no expone geolocalización; ubica el punto manualmente.';
			return;
		}
		gpsLoading = true;
		errorMessage = '';
		navigator.geolocation.getCurrentPosition(
			(pos) => {
				gpsLoading = false;
				const lon = Number(pos.coords.longitude.toFixed(6));
				const lat = Number(pos.coords.latitude.toFixed(6));
				if (forCapture) {
					captureLon = lon;
					captureLat = lat;
					captureMethod = 'gps';
					captureAccuracy = Math.round(pos.coords.accuracy);
					captureOriginalFix = [lon, lat];
				}
				mapInstance?.easeTo({ center: [lon, lat], zoom: 17 });
			},
			() => {
				gpsLoading = false;
				if (forCapture) {
					captureMethod = 'manual';
					captureAccuracy = null;
					captureOriginalFix = null;
				}
				errorMessage = 'No se pudo obtener GPS. Posiciona el mapa manualmente.';
			},
			{ enableHighAccuracy: true, timeout: 10000, maximumAge: 0 }
		);
	}

	async function handlePhotoSelect(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const rawFiles = input.files ? Array.from(input.files) : [];
		input.value = '';
		if (rawFiles.length === 0) return;

		const prepared = await Promise.all(rawFiles.map((f) => prepareImageForUpload(f)));
		const added = prepared.map((file) => ({
			file,
			previewUrl: URL.createObjectURL(file)
		}));
		pendingPhotos = [...pendingPhotos, ...added];
	}

	async function saveCapturedFeature(event: SubmitEvent) {
		event.preventDefault();
		const pid = session.activeProjectId;
		if (!pid || !captureMarkerTypeId) return;
		busy = true;
		errorMessage = '';
		successMessage = '';
		let savedFeature: GeoFeature | null = null;
		try {
			if (editingMode === 'admin_edit') {
				savedFeature = await api.features.adminEdit(pid, captureFeatureId, {
					marker_type_id: captureMarkerTypeId,
					lon: captureLon,
					lat: captureLat,
					comment: captureComment,
					reason: adminFeatureReason.trim(),
					expected_revision: captureRevision ?? undefined
				});
			} else {
				savedFeature = await api.features.upsert(pid, captureFeatureId, {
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
			}

			captureSubmissionId = savedFeature.properties.submission_id;
			captureRevision = savedFeature.properties.revision;

			const remaining: Array<{ file: File; previewUrl: string }> = [];
			let photoErr = '';
			for (const item of pendingPhotos) {
				try {
					const uploaded = await api.files.uploadFeaturePhoto(pid, savedFeature.id, item.file);
					activeFeaturePhotos = [...activeFeaturePhotos, uploaded];
					URL.revokeObjectURL(item.previewUrl);
				} catch (err) {
					remaining.push(item);
					if (!photoErr) {
						photoErr = err instanceof ApiClientError ? err.message : 'No se pudo subir una fotografía.';
					}
				}
			}
			pendingPhotos = remaining;

			const [subsRes] = await Promise.all([
				api.submissions.list(pid, '', 100, 0),
				refreshFeatures()
			]);
			projectSubmissions = subsRes.submissions;
			if (activeSubmission?.id === savedFeature.properties.submission_id) {
				await loadActiveSubmissionContext(pid, savedFeature.properties.submission_id);
			}

			if (photoErr) {
				errorMessage = `Punto guardado, pero falló una foto: ${photoErr}`;
			} else {
				successMessage =
					editingMode === 'admin_edit'
						? 'Corrección registrada en auditoría.'
						: 'Punto guardado correctamente.';
				const updated = features.find((f) => f.id === savedFeature?.id) ?? savedFeature;
				openFeatureDetail(updated);
			}
		} catch (err) {
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo guardar el punto.';
		} finally {
			busy = false;
		}
	}

	async function handleDeleteFeature() {
		const pid = session.activeProjectId;
		if (!pid || !selectedFeature) return;
		const deletedSubId = selectedFeature.properties.submission_id;
		busy = true;
		errorMessage = '';
		try {
			await api.features.remove(pid, selectedFeature.id);
			closeInspector();
			confirmDeleteFeature = false;
			successMessage = 'Punto eliminado.';
			const [subsRes] = await Promise.all([
				api.submissions.list(pid, '', 100, 0),
				refreshFeatures()
			]);
			projectSubmissions = subsRes.submissions;
			if (activeSubmission?.id === deletedSubId) {
				await loadActiveSubmissionContext(pid, deletedSubId);
			}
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

	// --- Admin categories ---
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
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo crear.';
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
			errorMessage = err instanceof ApiClientError ? err.message : 'No se pudo actualizar.';
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head>
	<title>Mapa · Territorio</title>
</svelte:head>

{#if !session.activeProject}
	<div class="flex h-full items-center justify-center p-6">
		<section class="max-w-md rounded-2xl border border-border bg-surface p-7 text-center shadow-(--shadow-sm)">
			<h1 class="font-display text-lg font-bold text-ink">Selecciona un proyecto</h1>
			<p class="mt-1.5 text-sm text-ink-muted">
				Elige un proyecto activo antes de abrir el mapa de relevamiento.
			</p>
			<a
				href="/proyectos"
				class="touch-target mt-4 inline-flex items-center gap-2 rounded-xl bg-brand px-5 text-sm font-semibold text-white"
			>
				Ir a Proyectos
			</a>
		</section>
	</div>
{:else}
	<div class="relative h-full w-full overflow-hidden bg-[#e6efe9]">
		<!-- Full-bleed MapLibre Canvas -->
		<div
			bind:this={mapContainer}
			class="h-full w-full {viewMode === 'list' ? 'invisible' : ''}"
			aria-label="Mapa territorial interactivo"
		></div>

		<!-- Accessible List Overlay when viewMode === 'list' -->
		{#if viewMode === 'list'}
			<div
				class="absolute inset-0 z-10 overflow-y-auto bg-canvas px-4 pb-8 sm:px-6 {activeSubmission || filterSubmissionId
					? 'pt-28'
					: 'pt-20'}"
			>
				<div class="mx-auto max-w-4xl space-y-3">
					{#if visibleFeatures.length === 0}
						<div class="rounded-2xl border border-dashed border-border bg-surface p-8 text-center">
							<p class="text-sm font-medium text-ink">No hay puntos visibles con estos filtros</p>
							<p class="mt-1 text-xs text-ink-muted">
								Prueba limpiando los filtros o vuelve al mapa para añadir un punto.
							</p>
						</div>
					{:else}
						<div class="grid gap-3 sm:grid-cols-2">
							{#each visibleFeatures as feat (feat.id)}
								<button
									type="button"
									onclick={() => openFeatureDetail(feat)}
									class="rounded-2xl border border-border bg-surface p-4 text-left shadow-(--shadow-xs) transition hover:border-brand-border hover:shadow-(--shadow-sm)"
								>
									<div class="flex items-center justify-between gap-2">
										<span class="inline-flex items-center gap-2 text-sm font-semibold text-ink">
											<span
												class="h-3 w-3 shrink-0 rounded-full border border-black/15"
												style="background-color: {feat.properties.category_snapshot?.color ?? '#1F5C45'}"
											></span>
											<span>{feat.properties.category_snapshot?.label ?? 'Categoría'}</span>
										</span>
										<span
											class="rounded-full border px-2.5 py-0.5 text-[11px] font-semibold {submissionBadgeClass(
												feat.properties.submission_status
											)}"
										>
											{submissionStatusLabel(feat.properties.submission_status)}
										</span>
									</div>
									<p class="mt-2 line-clamp-2 text-xs leading-relaxed text-ink-muted">
										{feat.properties.comment || 'Sin descripción registrada.'}
									</p>
									<div class="mt-2.5 flex items-center justify-between text-[11px] text-ink-subtle">
										<span class="font-semibold text-brand">
											{submissionDisplayName(feat.properties.submission_code, feat.properties.submission_label)}
										</span>
										<span class="tabular-nums">
											{feat.properties.photos.length}
											{feat.properties.photos.length === 1 ? 'foto' : 'fotos'} ·
											{formatDateTime(feat.properties.updated_at)}
										</span>
									</div>
								</button>
							{/each}
						</div>
					{/if}
				</div>
			</div>
		{/if}

		<!-- Floating Top HUD (Single compact row + optional 1-line context pill) -->
		{#if !placingPin}
			<div class="pointer-events-none absolute inset-x-3 top-3 z-20 flex flex-col gap-2 sm:inset-x-4 sm:top-4">
				<div class="flex items-center justify-between gap-2">
					<!-- Search + live count -->
					<search
						class="pointer-events-auto flex h-11 min-w-0 flex-1 items-center gap-2 rounded-xl border border-border bg-surface/94 px-3 shadow-(--shadow-sm) backdrop-blur-md sm:max-w-[340px]"
					>
						<Search class="h-4 w-4 shrink-0 text-ink-subtle" aria-hidden="true" />
						<label for="map-search-input" class="visually-hidden">Buscar puntos en el mapa</label>
						<input
							id="map-search-input"
							type="search"
							bind:value={searchQuery}
							placeholder="Buscar puntos…"
							class="min-w-0 flex-1 border-0 bg-transparent text-sm text-ink placeholder:text-ink-subtle focus:outline-none"
						/>
						<span
							class="tabular-nums shrink-0 rounded-full bg-brand-soft px-2 py-0.5 text-[11px] font-semibold text-brand"
						>
							{visibleFeatures.length}
						</span>
					</search>

					<!-- Compact right controls: Filters + Map/List toggle -->
					<div class="pointer-events-auto flex shrink-0 items-center gap-1.5">
						<button
							type="button"
							onclick={() => (filtersModalOpen = true)}
							aria-label="Filtros del mapa"
							class="inline-flex h-11 items-center gap-1.5 rounded-xl border px-3 text-xs font-semibold shadow-(--shadow-sm) backdrop-blur-md transition {activeFilterCount > 0
								? 'border-brand bg-brand-soft text-brand'
								: 'border-border bg-surface/94 text-ink hover:bg-surface'}"
						>
							<SlidersHorizontal class="h-4 w-4 shrink-0" aria-hidden="true" />
							<span class="hidden sm:inline">Filtros</span>
							{#if activeFilterCount > 0}
								<span class="tabular-nums rounded-full bg-brand px-1.5 py-0.5 text-[10px] font-bold text-white">
									{activeFilterCount}
								</span>
							{/if}
						</button>

						<button
							type="button"
							onclick={() => (viewMode = viewMode === 'map' ? 'list' : 'map')}
							aria-label={viewMode === 'map' ? 'Ver como lista' : 'Ver mapa'}
							class="inline-flex h-11 items-center gap-1.5 rounded-xl border border-border bg-surface/94 px-3 text-xs font-semibold text-ink shadow-(--shadow-sm) backdrop-blur-md transition hover:bg-surface"
						>
							{#if viewMode === 'map'}
								<List class="h-4 w-4 text-brand" aria-hidden="true" />
								<span class="hidden sm:inline">Lista</span>
							{:else}
								<MapIcon class="h-4 w-4 text-brand" aria-hidden="true" />
								<span class="hidden sm:inline">Mapa</span>
							{/if}
						</button>
					</div>
				</div>

				<!-- Compact 1-line context pill for Active Relevamiento or Active Filter -->
				{#if activeSubmission}
					<div class="pointer-events-auto flex h-10 w-fit max-w-full items-center gap-1.5 rounded-full border border-brand-border bg-surface/95 pr-1.5 pl-3 text-xs shadow-(--shadow-sm) backdrop-blur-md">
						<span class="h-2 w-2 shrink-0 rounded-full bg-brand" aria-hidden="true"></span>
						<span class="truncate font-semibold text-ink">
							{submissionDisplayName(activeSubmission.code, activeSubmission.label)}
						</span>
						<span class="tabular-nums shrink-0 text-[11px] text-ink-muted">
							· {activeSubmissionFeatureCount} pts
						</span>

						<button
							type="button"
							onclick={() => {
								filterSubmissionId = filterSubmissionId === activeSubmission?.id ? '' : (activeSubmission?.id ?? '');
								refreshFeatures({ fitToResults: Boolean(filterSubmissionId) });
							}}
							class="ml-1 shrink-0 rounded-full px-2 py-1 text-[11px] font-semibold transition {filterSubmissionId === activeSubmission.id
								? 'bg-brand text-white'
								: 'bg-canvas text-ink-muted hover:text-ink'}"
						>
							{filterSubmissionId === activeSubmission.id ? 'Solo este' : 'Ver todos'}
						</button>

						<button
							type="button"
							onclick={() => {
								confirmFinalizeActive = false;
								activeSubSheetOpen = true;
							}}
							aria-label="Opciones del relevamiento activo"
							class="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-canvas text-ink hover:bg-surface-subtle"
						>
							<MoreHorizontal class="h-4 w-4" aria-hidden="true" />
						</button>
					</div>
				{:else if filterSubmissionId}
					<div class="pointer-events-auto flex h-9 w-fit max-w-full items-center gap-2 rounded-full border border-brand-border bg-surface/95 pr-1.5 pl-3 text-xs shadow-(--shadow-sm) backdrop-blur-md">
						<span class="truncate font-semibold text-brand">
							Relevamiento: {filteredSubmissionName}
						</span>
						<button
							type="button"
							onclick={() => {
								filterSubmissionId = '';
								if (linkedSubmissionId) {
									goto('/mapa', { replaceState: true, noScroll: true });
								}
								refreshFeatures();
							}}
							aria-label="Quitar filtro de relevamiento"
							class="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-canvas text-ink-muted hover:text-ink"
						>
							<X class="h-3.5 w-3.5" aria-hidden="true" />
						</button>
					</div>
				{/if}

				<!-- Inline Feedback Toasts -->
				{#if errorMessage}
					<div
						role="alert"
						class="pointer-events-auto flex max-w-md items-center justify-between gap-2 rounded-xl border border-danger-border bg-danger-soft/95 px-3.5 py-2.5 text-xs font-medium text-danger shadow-(--shadow-sm) backdrop-blur-md"
					>
						<span class="flex items-center gap-2">
							<AlertCircle class="h-4 w-4 shrink-0" aria-hidden="true" />
							<span>{errorMessage}</span>
						</span>
						<button type="button" onclick={() => (errorMessage = '')} aria-label="Descartar aviso">
							<X class="h-3.5 w-3.5" aria-hidden="true" />
						</button>
					</div>
				{/if}

				{#if successMessage}
					<div
						role="status"
						aria-live="polite"
						class="pointer-events-auto flex max-w-md items-center justify-between gap-2 rounded-xl border border-brand-border bg-brand-soft/95 px-3.5 py-2.5 text-xs font-medium text-brand shadow-(--shadow-sm) backdrop-blur-md"
					>
						<span class="flex items-center gap-2">
							<CheckCircle2 class="h-4 w-4 shrink-0" aria-hidden="true" />
							<span>{successMessage}</span>
						</span>
						<button type="button" onclick={() => (successMessage = '')} aria-label="Descartar aviso">
							<X class="h-3.5 w-3.5" aria-hidden="true" />
						</button>
					</div>
				{/if}

				{#if truncated}
					<div
						class="pointer-events-auto max-w-md rounded-xl border border-[#e7c9ae] bg-accent-soft/95 px-3.5 py-2 text-xs text-accent shadow-(--shadow-xs)"
					>
						Mostrando los primeros 500 puntos del área visible. Acerca el mapa para ver el resto.
					</div>
				{/if}
			</div>
		{/if}

		<!-- Pin Placement Reticle & Floating Dock -->
		{#if placingPin && viewMode === 'map'}
			<div
				class="pointer-events-none absolute inset-0 z-10 flex items-center justify-center"
				aria-hidden="true"
			>
				<div class="-translate-y-4 flex flex-col items-center">
					<div
						class="flex h-9 w-9 items-center justify-center rounded-full border-[3px] border-white bg-brand text-white shadow-lg"
					>
						<MapPin class="h-4 w-4" />
					</div>
					<div class="mt-1 h-1.5 w-3.5 rounded-full bg-ink/30 blur-[1px]"></div>
				</div>
			</div>

			<div
				class="absolute bottom-20 left-1/2 z-20 flex w-[min(94vw,520px)] -translate-x-1/2 flex-wrap items-center justify-between gap-2 rounded-2xl bg-ink/92 px-4 py-2.5 text-white shadow-(--shadow-float) backdrop-blur-md sm:bottom-6"
			>
				<span class="text-xs font-medium text-white/90">
					Mueve el mapa para ubicar el punto
				</span>
				<div class="flex items-center gap-1.5">
					<button
						type="button"
						disabled={gpsLoading}
						onclick={() => requestGpsFix(true)}
						class="inline-flex h-9 items-center gap-1.5 rounded-xl bg-white/12 px-3 text-xs font-semibold text-white transition hover:bg-white/20 disabled:opacity-60"
					>
						<Crosshair class="h-3.5 w-3.5" aria-hidden="true" />
						<span>{gpsLoading ? 'GPS…' : 'Mi GPS'}</span>
					</button>
					<button
						type="button"
						onclick={confirmPinPlacement}
						class="inline-flex h-9 items-center rounded-xl bg-brand px-3.5 text-xs font-semibold text-white transition hover:bg-brand-hover"
					>
						Confirmar ubicación
					</button>
					<button
						type="button"
						onclick={cancelPinPlacement}
						aria-label="Cancelar"
						class="inline-flex h-9 w-9 items-center justify-center rounded-xl bg-white/10 text-white/80 hover:bg-white/20"
					>
						<X class="h-4 w-4" aria-hidden="true" />
					</button>
				</div>
			</div>
		{/if}

		<!-- Bottom-Left Basemap Popover & Desktop Coordinates -->
		{#if viewMode === 'map' && !placingPin}
			<div class="pointer-events-none absolute bottom-9 left-3 z-20 flex flex-col items-start gap-2 sm:bottom-10 sm:left-4">
				{#if basemapMenuOpen}
					<div
						role="menu"
						aria-label="Seleccionar mapa base"
						class="pointer-events-auto flex flex-col overflow-hidden rounded-xl border border-border bg-surface/96 p-1 shadow-(--shadow-float) backdrop-blur-md"
					>
						{#each Object.values(BASEMAPS) as bm (bm.id)}
							<button
								type="button"
								role="menuitem"
								onclick={() => {
									setBasemap(bm.id);
									basemapMenuOpen = false;
								}}
								class="rounded-lg px-3 py-2 text-left text-xs font-semibold transition {activeBasemap === bm.id
									? 'bg-brand-soft text-brand'
									: 'text-ink-muted hover:bg-surface-subtle hover:text-ink'}"
							>
								{bm.label}
							</button>
						{/each}
					</div>
				{/if}

				<button
					type="button"
					onclick={() => (basemapMenuOpen = !basemapMenuOpen)}
					aria-expanded={basemapMenuOpen}
					aria-label="Cambiar capa base del mapa"
					class="pointer-events-auto inline-flex h-10 items-center gap-1.5 rounded-xl border border-border bg-surface/94 px-3 text-xs font-semibold text-ink shadow-(--shadow-sm) backdrop-blur-md transition hover:bg-surface"
				>
					<Layers class="h-4 w-4 text-brand" aria-hidden="true" />
					<span>{BASEMAPS[activeBasemap].label}</span>
				</button>

				<div
					class="tabular-nums hidden rounded-lg border border-border bg-surface/85 px-2.5 py-1 text-[11px] font-medium text-ink-muted backdrop-blur-sm lg:block"
				>
					{viewCenterLat.toFixed(4)}, {viewCenterLon.toFixed(4)}
				</div>
			</div>

			<!-- Bottom-Right Navigation Controls & Primary FAB -->
			{#if !isDesktop || panelMode === 'none'}
				<div class="pointer-events-auto absolute right-3 bottom-9 z-20 flex flex-col items-end gap-2 sm:right-4 sm:bottom-10">
					<div class="hidden flex-col overflow-hidden rounded-xl border border-border bg-surface/94 shadow-(--shadow-sm) backdrop-blur-md lg:flex">
						<button
							type="button"
							onclick={() => mapInstance?.zoomIn()}
							aria-label="Acercar mapa"
							class="flex h-10 w-10 items-center justify-center text-ink transition hover:bg-surface-subtle"
						>
							<Plus class="h-4 w-4" aria-hidden="true" />
						</button>
						<div class="h-px bg-border"></div>
						<button
							type="button"
							onclick={() => mapInstance?.zoomOut()}
							aria-label="Alejar mapa"
							class="flex h-10 w-10 items-center justify-center text-ink transition hover:bg-surface-subtle"
						>
							<Minus class="h-4 w-4" aria-hidden="true" />
						</button>
					</div>

					<div class="flex flex-col overflow-hidden rounded-xl border border-border bg-surface/94 shadow-(--shadow-sm) backdrop-blur-md">
						<button
							type="button"
							onclick={() => requestGpsFix(placingPin)}
							aria-label="Ir a mi ubicación GPS"
							title="Mi ubicación GPS"
							class="flex h-11 w-11 items-center justify-center text-ink transition hover:bg-surface-subtle"
						>
							<Crosshair class="h-4 w-4 text-brand" aria-hidden="true" />
						</button>
						<div class="hidden h-px bg-border lg:block"></div>
						<button
							type="button"
							onclick={centerOnProject}
							aria-label="Centrar en proyecto"
							title="Centrar en proyecto"
							class="hidden h-10 w-10 items-center justify-center text-ink transition hover:bg-surface-subtle lg:flex"
						>
							<LocateFixed class="h-4 w-4" aria-hidden="true" />
						</button>
					</div>

					{#if session.activeProject.config?.participation_mode !== 'survey_only' && session.activeProject.status !== 'archived' && (session.activeProject.status !== 'draft' || session.isAdmin)}
						<button
							type="button"
							onclick={startNewCapture}
							class="inline-flex h-12 items-center gap-2 rounded-2xl bg-brand px-4 text-sm font-semibold text-white shadow-(--shadow-float) transition hover:bg-brand-hover"
						>
							<Plus class="h-4 w-4" aria-hidden="true" />
							<span>Nuevo punto</span>
						</button>
					{/if}
				</div>
			{/if}
		{/if}

		<!-- Desktop Floating Slide-over Drawer (Inspector or Capture) -->
		{#if isDesktop && panelMode !== 'none' && viewMode === 'map'}
			<aside
				aria-label={panelMode === 'capture' ? 'Nuevo punto' : 'Detalle del punto'}
				class="absolute top-[76px] right-4 bottom-11 z-20 hidden w-[360px] flex-col overflow-hidden rounded-2xl border border-border bg-surface/96 shadow-(--shadow-float) backdrop-blur-md lg:flex"
			>
				{#if panelMode === 'capture'}
					<div class="flex items-center justify-between border-b border-border px-4 py-3.5">
						<h2 class="font-display text-base font-bold text-ink">
							{editingMode === 'create'
								? 'Registrar punto'
								: editingMode === 'admin_edit'
									? 'Corregir punto (Admin)'
									: 'Editar punto'}
						</h2>
						<button
							type="button"
							onclick={closeInspector}
							aria-label="Cerrar panel"
							class="inline-flex h-8 w-8 items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
						>
							<X class="h-4 w-4" aria-hidden="true" />
						</button>
					</div>
					<div class="flex-1 overflow-y-auto p-4">
						{@render captureFormContent()}
					</div>
				{:else if panelMode === 'detail' && selectedFeature}
					<div class="flex items-start justify-between gap-2 border-b border-border px-4 py-3.5">
						<div class="min-w-0">
							<div class="flex items-center gap-2">
								<span
									class="h-3 w-3 shrink-0 rounded-full border border-black/15"
									style="background-color: {selectedFeature.properties.category_snapshot?.color ?? '#1F5C45'}"
								></span>
								<span
									class="rounded-full border px-2 py-0.5 text-[11px] font-semibold {submissionBadgeClass(
										selectedFeature.properties.submission_status
									)}"
								>
									{submissionStatusLabel(selectedFeature.properties.submission_status)}
								</span>
							</div>
							<h2 class="font-display mt-1.5 truncate text-base font-bold text-ink">
								{selectedFeature.properties.category_snapshot?.label ?? 'Punto'}
							</h2>
						</div>
						<button
							type="button"
							onclick={closeInspector}
							aria-label="Cerrar detalle"
							class="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-ink-muted hover:bg-surface-subtle"
						>
							<X class="h-4 w-4" aria-hidden="true" />
						</button>
					</div>
					<div class="flex-1 overflow-y-auto p-4">
						{@render detailContent()}
					</div>
				{/if}
			</aside>
		{/if}
	</div>

	<!-- Mobile Sheet (<dialog>) for Capture or Detail -->
	{#if !isDesktop}
		<ModalDialog
			bind:open={
				() => panelMode !== 'none',
				(v) => {
					if (!v) closeInspector();
				}
			}
			variant="sheet"
			title={panelMode === 'capture'
				? editingMode === 'create'
					? 'Registrar punto'
					: editingMode === 'admin_edit'
						? 'Corregir punto (Admin)'
						: 'Editar punto'
				: (selectedFeature?.properties.category_snapshot?.label ?? 'Detalle del punto')}
		>
			{#if panelMode === 'capture'}
				{@render captureFormContent()}
			{:else if panelMode === 'detail' && selectedFeature}
				{@render detailContent()}
			{/if}
		</ModalDialog>
	{/if}

	<!-- Categories Management Modal (<dialog>, Admin only) -->
	{#if session.isAdmin}
		<ModalDialog
			bind:open={categoriesModalOpen}
			title="Categorías del mapa"
			subtitle="Configura los tipos de marcadores disponibles para este proyecto."
			size="md"
		>
			<div class="space-y-5">
				<div class="flex items-center justify-between gap-2">
					<span class="text-xs font-medium text-ink-muted">
						{markerTypes.length} {markerTypes.length === 1 ? 'categoría' : 'categorías'}
					</span>
				</div>

				<form onsubmit={handleCreateCategory} class="space-y-3 rounded-xl border border-border bg-canvas p-3.5">
					<p class="text-xs font-semibold text-ink">Nueva categoría</p>
					<div class="grid grid-cols-[1fr_auto] gap-2">
						<div>
							<label for="cat-label-input" class="visually-hidden">Nombre de categoría</label>
							<input
								id="cat-label-input"
								type="text"
								bind:value={newCatLabel}
								placeholder="Ej. Arbolado y sombra"
								required
								class="touch-target w-full rounded-xl border border-border bg-surface px-3 text-sm text-ink"
							/>
						</div>
						<div>
							<label for="cat-color-input" class="visually-hidden">Color</label>
							<input
								id="cat-color-input"
								type="color"
								bind:value={newCatColor}
								class="h-11 w-12 cursor-pointer rounded-xl border border-border bg-surface p-1"
							/>
						</div>
					</div>
					<div class="flex flex-wrap items-center gap-4 text-xs text-ink-muted">
						<label class="inline-flex items-center gap-1.5">
							<input type="checkbox" bind:checked={newCatReqPhoto} class="accent-brand" />
							<span>Foto obligatoria</span>
						</label>
						<label class="inline-flex items-center gap-1.5">
							<input type="checkbox" bind:checked={newCatReqComment} class="accent-brand" />
							<span>Comentario obligatorio</span>
						</label>
					</div>
					<button
						type="submit"
						disabled={busy}
						class="touch-target w-full rounded-xl bg-brand px-4 text-xs font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
					>
						Agregar categoría
					</button>
				</form>

				<ul class="divide-y divide-border rounded-xl border border-border bg-surface">
					{#each markerTypes as mt (mt.id)}
						<li class="flex items-center justify-between gap-2 px-3.5 py-2.5 text-xs">
							<div class="flex min-w-0 items-center gap-2.5">
								<span
									class="h-3.5 w-3.5 shrink-0 rounded-full border border-black/15"
									style="background-color: {mt.color}"
								></span>
								<div class="min-w-0">
									<p class="truncate font-semibold text-ink">
										{mt.label} {!mt.active ? '(inactiva)' : ''}
									</p>
									<p class="tabular-nums text-[11px] text-ink-subtle">
										{mt.feature_count} {mt.feature_count === 1 ? 'punto' : 'puntos'}
									</p>
								</div>
							</div>

							{#if confirmDeleteCatId === mt.id}
								<div class="flex items-center gap-1">
									<button
										type="button"
										onclick={() => handleDeleteCategory(mt.id)}
										class="rounded-lg bg-danger px-2.5 py-1 text-[11px] font-semibold text-white"
									>
										Confirmar
									</button>
									<button
										type="button"
										onclick={() => (confirmDeleteCatId = null)}
										class="rounded-lg border border-border px-2 py-1 text-[11px] text-ink-muted"
									>
										Cancelar
									</button>
								</div>
							{:else}
								<button
									type="button"
									onclick={() => (confirmDeleteCatId = mt.id)}
									aria-label="Eliminar o desactivar {mt.label}"
									class="inline-flex h-8 w-8 items-center justify-center rounded-lg text-ink-muted hover:bg-danger-soft hover:text-danger"
								>
									<Trash2 class="h-3.5 w-3.5" aria-hidden="true" />
								</button>
							{/if}
						</li>
					{/each}
				</ul>
			</div>
		</ModalDialog>
	{/if}

	<!-- Native Photo Lightbox (<dialog>) -->
	<ModalDialog
		open={lightboxPhoto !== null}
		title={lightboxPhoto?.label ?? 'Fotografía'}
		size="xl"
		onclose={() => (lightboxPhoto = null)}
	>
		{#if lightboxPhoto}
			<img
				src={lightboxPhoto.url}
				alt={lightboxPhoto.label}
				class="mx-auto max-h-[75dvh] w-auto rounded-xl object-contain"
			/>
		{/if}
	</ModalDialog>

	<!-- Pick or Start Relevamiento Modal when adding point without active draft -->
	<ModalDialog
		bind:open={pickSubmissionModalOpen}
		title="¿A qué relevamiento pertenece este punto?"
		subtitle="Inicia un nuevo relevamiento o elige uno en curso para agrupar tus puntos."
		size="sm"
	>
		<div class="space-y-4">
			<form onsubmit={createAndStartCapture} class="space-y-3 rounded-xl border border-border bg-canvas p-3.5">
				<label for="quick-sub-label" class="block text-xs font-semibold text-ink">
					Nuevo relevamiento (nombre opcional)
				</label>
				<input
					id="quick-sub-label"
					type="text"
					maxlength="120"
					bind:value={quickSubLabel}
					placeholder="Ej. Relevamiento A"
					class="touch-target w-full rounded-xl border border-border bg-surface px-3 text-sm text-ink"
				/>
				<button
					type="submit"
					disabled={busy}
					class="touch-target w-full rounded-xl bg-brand px-4 text-xs font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
				>
					{busy ? 'Creando…' : 'Iniciar relevamiento y ubicar punto'}
				</button>
			</form>

			{#if draftSubmissionsForUser.length > 0}
				<div class="space-y-2">
					<p class="text-xs font-semibold text-ink-muted">O continuar un relevamiento en curso:</p>
					<div class="max-h-48 space-y-1.5 overflow-y-auto">
						{#each draftSubmissionsForUser as sub (sub.id)}
							<button
								type="button"
								onclick={() => selectExistingDraftAndCapture(sub)}
								class="touch-target flex w-full items-center justify-between gap-2 rounded-xl border border-border bg-surface px-3 py-2 text-left text-xs hover:border-brand-border hover:bg-canvas"
							>
								<span class="truncate font-semibold text-ink">
									{submissionDisplayName(sub.code, sub.label)}
								</span>
								<span class="shrink-0 text-ink-subtle">
									{sub.feature_count} {sub.feature_count === 1 ? 'punto' : 'puntos'}
								</span>
							</button>
						{/each}
					</div>
				</div>
			{/if}
		</div>
	</ModalDialog>

	<!-- Filters Sheet (<dialog>) -->
	<ModalDialog
		bind:open={filtersModalOpen}
		variant="sheet"
		title="Filtros del mapa"
		subtitle="Filtra por relevamiento, categoría o estado."
	>
		<div class="space-y-4">
			<div>
				<label for="submission-filter" class="mb-1.5 block text-xs font-semibold text-ink">
					Relevamiento
				</label>
				<select
					id="submission-filter"
					bind:value={filterSubmissionId}
					onchange={() => refreshFeatures({ fitToResults: Boolean(filterSubmissionId) })}
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink"
				>
					<option value="">Todos los relevamientos</option>
					{#each projectSubmissions as sub (sub.id)}
						<option value={sub.id}>{submissionDisplayName(sub.code, sub.label)}</option>
					{/each}
				</select>
			</div>

			<div>
				<span class="mb-1.5 block text-xs font-semibold text-ink">Categoría</span>
				<div class="flex flex-wrap gap-1.5">
					<button
						type="button"
						onclick={() => {
							filterCategoryId = '';
							refreshFeatures();
						}}
						class="inline-flex h-9 items-center gap-1.5 rounded-full border px-3 text-xs font-medium transition {filterCategoryId === ''
							? 'border-ink bg-ink text-white'
							: 'border-border bg-canvas text-ink hover:bg-surface-subtle'}"
					>
						<span>Todas</span>
					</button>
					{#each markerTypes as mt (mt.id)}
						{@const count = categoryCounts.get(mt.id) ?? 0}
						<button
							type="button"
							onclick={() => {
								filterCategoryId = filterCategoryId === mt.id ? '' : mt.id;
								refreshFeatures();
							}}
							class="inline-flex h-9 items-center gap-1.5 rounded-full border px-3 text-xs font-medium transition {filterCategoryId === mt.id
								? 'border-ink bg-ink text-white'
								: 'border-border bg-canvas text-ink hover:bg-surface-subtle'}"
						>
							<span
								class="h-2.5 w-2.5 shrink-0 rounded-full border border-black/20"
								style="background-color: {mt.color}"
								aria-hidden="true"
							></span>
							<span>{mt.label}</span>
							{#if count > 0}
								<span class="tabular-nums opacity-70">{count}</span>
							{/if}
						</button>
					{/each}
				</div>
			</div>

			<div>
				<label for="status-filter" class="mb-1.5 block text-xs font-semibold text-ink">
					Estado
				</label>
				<select
					id="status-filter"
					bind:value={filterStatus}
					onchange={() => refreshFeatures()}
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink"
				>
					<option value="">Todos los estados</option>
					<option value="finalized">Finalizados</option>
					<option value="reviewed">Revisados</option>
					<option value="draft">Borradores</option>
				</select>
			</div>

			{#if session.isAdmin}
				<div class="border-t border-border pt-3">
					<button
						type="button"
						onclick={() => {
							filtersModalOpen = false;
							categoriesModalOpen = true;
						}}
						class="touch-target flex w-full items-center justify-between rounded-xl border border-border bg-canvas px-3.5 text-xs font-semibold text-ink hover:bg-surface-subtle"
					>
						<span>Administrar categorías del mapa</span>
						<ArrowRight class="h-3.5 w-3.5 text-ink-muted" aria-hidden="true" />
					</button>
				</div>
			{/if}

			<div class="flex gap-2 pt-1">
				<button
					type="button"
					onclick={() => {
						filterCategoryId = '';
						filterSubmissionId = '';
						filterStatus = '';
						refreshFeatures();
					}}
					class="touch-target flex-1 rounded-xl border border-border bg-canvas px-4 text-xs font-semibold text-ink hover:bg-surface-subtle"
				>
					Limpiar filtros
				</button>
				<button
					type="button"
					onclick={() => (filtersModalOpen = false)}
					class="touch-target flex-1 rounded-xl bg-brand px-4 text-xs font-semibold text-white hover:bg-brand-hover"
				>
					Aplicar
				</button>
			</div>
		</div>
	</ModalDialog>

	<!-- Active Relevamiento Actions Sheet (<dialog>) -->
	{#if activeSubmission}
		<ModalDialog
			bind:open={activeSubSheetOpen}
			variant="sheet"
			title={submissionDisplayName(activeSubmission.code, activeSubmission.label)}
			subtitle="{activeSubmissionFeatureCount} {activeSubmissionFeatureCount === 1 ? 'punto vinculado' : 'puntos vinculados'}"
		>
			<div class="space-y-3">
				{#if session.activeProject.config?.participation_mode !== 'survey_only'}
					<button
						type="button"
						onclick={() => {
							const id = activeSubmission?.id;
							activeSubSheetOpen = false;
							if (id) beginPinPlacementForSubmission(id);
						}}
						class="touch-target flex w-full items-center justify-center gap-2 rounded-xl bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover"
					>
						<Plus class="h-4 w-4" aria-hidden="true" />
						<span>Agregar punto</span>
					</button>
				{/if}

				{#if session.activeProject.config?.participation_mode !== 'map_only'}
					<a
						href={`/encuestas/relevamiento?id=${encodeURIComponent(activeSubmission.id)}`}
						class="touch-target flex w-full items-center justify-center gap-2 rounded-xl border border-border bg-canvas px-4 text-sm font-semibold text-ink hover:bg-surface-subtle"
					>
						<ClipboardList class="h-4 w-4 text-brand" aria-hidden="true" />
						<span>Abrir encuesta</span>
					</a>
				{/if}

				{#if confirmFinalizeActive}
					<div class="space-y-2 rounded-xl border border-brand-border bg-brand-soft/60 p-3 text-xs text-ink">
						<p class="font-semibold">¿Finalizar este relevamiento?</p>
						<p class="text-ink-muted">Pasará a solo lectura para facilitadores.</p>
						<div class="flex gap-2">
							<button
								type="button"
								disabled={busy}
								onclick={finalizeActiveSubmission}
								class="touch-target flex-1 rounded-xl bg-brand px-3 font-semibold text-white hover:bg-brand-hover disabled:opacity-60"
							>
								Confirmar cierre
							</button>
							<button
								type="button"
								onclick={() => (confirmFinalizeActive = false)}
								class="touch-target rounded-xl border border-border bg-surface px-3 text-ink"
							>
								Cancelar
							</button>
						</div>
					</div>
				{:else}
					<button
						type="button"
						onclick={() => (confirmFinalizeActive = true)}
						class="touch-target flex w-full items-center justify-center rounded-xl bg-brand px-4 text-sm font-semibold text-white hover:bg-brand-hover"
					>
						Finalizar relevamiento
					</button>
				{/if}

				<button
					type="button"
					onclick={clearActiveSubmission}
					class="touch-target flex w-full items-center justify-center rounded-xl border border-border bg-surface px-4 text-sm font-medium text-ink-muted hover:text-ink"
				>
					Salir de este relevamiento
				</button>
			</div>
		</ModalDialog>
	{/if}
{/if}

{#snippet captureFormContent()}
	<form onsubmit={saveCapturedFeature} class="space-y-4">
		<div class="rounded-xl border border-border bg-canvas px-3 py-2.5 text-xs">
			<div class="flex items-center justify-between gap-2">
				<span class="font-semibold text-ink">{captureMethodLabel(captureMethod)}</span>
				{#if captureAccuracy !== null}
					<span class="tabular-nums text-ink-subtle">±{captureAccuracy} m</span>
				{/if}
			</div>
			<p class="tabular-nums mt-1 text-[11px] text-ink-muted">
				Lat {captureLat.toFixed(5)}, Lon {captureLon.toFixed(5)}
			</p>
		</div>

		<div>
			<label for="capture-cat" class="mb-1.5 block text-xs font-semibold text-ink">
				Categoría
			</label>
			{#if activeCategories.length === 0}
				<div class="rounded-xl border border-[#e7c9ae] bg-accent-soft px-3 py-2.5 text-xs text-accent">
					Este proyecto aún no tiene categorías de mapa.
					{#if session.isAdmin}
						<button
							type="button"
							onclick={() => (categoriesModalOpen = true)}
							class="ml-1 font-semibold underline"
						>
							Crear categoría
						</button>
					{:else}
						Solicita a un administrador que cree al menos una categoría.
					{/if}
				</div>
			{:else}
				<select
					id="capture-cat"
					bind:value={captureMarkerTypeId}
					required
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
				>
					{#each activeCategories as cat (cat.id)}
						<option value={cat.id}>{cat.label}</option>
					{/each}
				</select>
			{/if}
		</div>

		<div>
			<label for="capture-comment" class="mb-1.5 block text-xs font-semibold text-ink">
				Observación / propuesta
			</label>
			<textarea
				id="capture-comment"
				rows="3"
				bind:value={captureComment}
				placeholder="Describe qué ocurre en este punto o qué mejora se propone…"
				class="w-full rounded-xl border border-border bg-canvas p-3 text-sm text-ink focus:border-brand focus:bg-surface"
			></textarea>
		</div>

		<div>
			<span class="mb-1.5 block text-xs font-semibold text-ink">
				Fotografías de respaldo
			</span>
			<div class="grid grid-cols-2 gap-2">
				<label
					for="capture-photo-camera"
					class="touch-target flex cursor-pointer items-center justify-center gap-1.5 rounded-xl border border-dashed border-brand bg-brand-soft/40 px-2.5 py-2 text-xs font-semibold text-brand transition hover:bg-brand-soft/70"
				>
					<Camera class="h-4 w-4 shrink-0" aria-hidden="true" />
					<span>Tomar foto</span>
				</label>
				<label
					for="capture-photo-gallery"
					class="touch-target flex cursor-pointer items-center justify-center gap-1.5 rounded-xl border border-border-strong bg-canvas px-2.5 py-2 text-xs font-semibold text-ink transition hover:border-brand hover:bg-surface-subtle"
				>
					<ImageIcon class="h-4 w-4 shrink-0 text-brand" aria-hidden="true" />
					<span>Elegir de galería</span>
				</label>
			</div>
			<input
				id="capture-photo-camera"
				type="file"
				accept="image/*"
				capture="environment"
				onchange={handlePhotoSelect}
				class="visually-hidden"
			/>
			<input
				id="capture-photo-gallery"
				type="file"
				accept="image/*"
				multiple
				onchange={handlePhotoSelect}
				class="visually-hidden"
			/>

			{#if activeFeaturePhotos.length > 0 && editingMode !== 'create'}
				<div class="mt-2.5 grid grid-cols-3 gap-2">
					{#each activeFeaturePhotos as photo, idx (photo.id)}
						<div class="relative overflow-hidden rounded-lg border border-border bg-canvas">
							<img src={photo.thumb_url} alt="Foto guardada {idx + 1}" class="h-16 w-full object-cover" />
							<button
								type="button"
								onclick={() => handleDeletePhoto(photo.id)}
								aria-label="Eliminar foto guardada {idx + 1}"
								class="absolute top-1 right-1 inline-flex h-6 w-6 items-center justify-center rounded bg-ink/80 text-white hover:bg-danger"
							>
								<Trash2 class="h-3 w-3" aria-hidden="true" />
							</button>
						</div>
					{/each}
				</div>
			{/if}

			{#if pendingPhotos.length > 0}
				<p class="mt-2 text-xs font-medium text-brand">
					{pendingPhotos.length} {pendingPhotos.length === 1 ? 'foto lista' : 'fotos listas'} para subir al guardar:
				</p>
				<div class="mt-1.5 grid grid-cols-3 gap-2">
					{#each pendingPhotos as item, idx (item.previewUrl)}
						<div class="relative overflow-hidden rounded-lg border border-brand-border bg-canvas">
							<img src={item.previewUrl} alt="Vista previa {idx + 1}" class="h-16 w-full object-cover" />
							<button
								type="button"
								onclick={() => removePendingPhoto(idx)}
								aria-label="Quitar foto pendiente {idx + 1}"
								class="absolute top-1 right-1 inline-flex h-6 w-6 items-center justify-center rounded bg-ink/80 text-white hover:bg-danger"
							>
								<X class="h-3 w-3" aria-hidden="true" />
							</button>
						</div>
					{/each}
				</div>
			{/if}
		</div>

		{#if editingMode === 'admin_edit'}
			<div>
				<label for="capture-admin-reason" class="mb-1.5 block text-xs font-semibold text-ink">
					Motivo de corrección (auditoría, mín. 5 caracteres)
				</label>
				<input
					id="capture-admin-reason"
					type="text"
					bind:value={adminFeatureReason}
					required
					minlength="5"
					maxlength="500"
					placeholder="Ej. Ajuste de ubicación y categoría tras revisión"
					class="touch-target w-full rounded-xl border border-border bg-canvas px-3 text-sm text-ink focus:border-brand focus:bg-surface"
				/>
			</div>
		{/if}

		<div class="flex gap-2 pt-1">
			<button
				type="submit"
				disabled={busy || activeCategories.length === 0}
				class="touch-target flex-1 rounded-xl bg-brand px-4 text-sm font-semibold text-white transition hover:bg-brand-hover disabled:opacity-60"
			>
				{busy ? 'Guardando…' : editingMode === 'admin_edit' ? 'Guardar corrección' : 'Guardar punto'}
			</button>
			<button
				type="button"
				onclick={() => {
					panelMode = 'none';
					placingPin = true;
				}}
				class="touch-target rounded-xl border border-border bg-canvas px-3 text-xs font-semibold text-ink hover:bg-surface-subtle"
			>
				Mover pin
			</button>
		</div>
	</form>
{/snippet}

{#snippet detailContent()}
	{#if selectedFeature}
		<div class="space-y-4">
			<div class="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-brand-border bg-brand-soft/50 px-3 py-2 text-xs">
				<button
					type="button"
					onclick={() => {
						if (!selectedFeature) return;
						filterSubmissionId = selectedFeature.properties.submission_id;
						refreshFeatures();
					}}
					class="truncate font-semibold text-brand hover:underline"
					title="Filtrar mapa por este relevamiento"
				>
					{submissionDisplayName(
						selectedFeature.properties.submission_code,
						selectedFeature.properties.submission_label
					)}
				</button>
				<span class="text-[11px] font-medium text-ink-muted">
					{selectedFeature.properties.submission_status === 'draft'
						? 'En curso'
						: submissionStatusLabel(selectedFeature.properties.submission_status)}
				</span>
			</div>

			<p class="text-sm leading-relaxed text-ink">
				{selectedFeature.properties.comment || 'Sin comentario registrado.'}
			</p>

			<div class="grid grid-cols-2 gap-2">
				<div class="rounded-xl border border-border bg-canvas p-2.5">
					<p class="text-[10px] font-semibold tracking-wider text-ink-subtle uppercase">Captura</p>
					<p class="mt-0.5 text-xs font-semibold text-ink">
						{captureMethodLabel(selectedFeature.properties.capture_method)}
						{#if selectedFeature.properties.accuracy_m !== null}
							(±{Math.round(selectedFeature.properties.accuracy_m)} m)
						{/if}
					</p>
				</div>
				<div class="rounded-xl border border-border bg-canvas p-2.5">
					<p class="text-[10px] font-semibold tracking-wider text-ink-subtle uppercase">Coordenadas</p>
					<p class="tabular-nums mt-0.5 text-xs font-semibold text-ink">
						{selectedFeature.geometry.coordinates[1].toFixed(5)}, {selectedFeature.geometry.coordinates[0].toFixed(5)}
					</p>
				</div>
			</div>

			<p class="text-xs text-ink-muted">
				Registrado por <strong class="text-ink">{selectedFeature.properties.facilitator_name}</strong>
				· {formatDateTime(selectedFeature.properties.updated_at)}
			</p>

			{#if activeFeaturePhotos.length > 0}
				<div class="grid grid-cols-2 gap-2">
					{#each activeFeaturePhotos as photo, idx (photo.id)}
						<div class="group relative overflow-hidden rounded-xl border border-border bg-canvas">
							<button
								type="button"
								onclick={() =>
									(lightboxPhoto = {
										url: photo.url,
										label: `${selectedFeature?.properties.category_snapshot?.label ?? 'Punto'} · Foto ${idx + 1}`
									})}
								class="block w-full"
							>
								<img
									src={photo.thumb_url}
									alt="Evidencia {idx + 1}"
									class="h-28 w-full object-cover transition group-hover:scale-105"
								/>
							</button>
							{#if selectedFeature.properties.submission_status === 'draft' || session.isAdmin}
								<button
									type="button"
									onclick={() => handleDeletePhoto(photo.id)}
									aria-label="Eliminar foto {idx + 1}"
									class="absolute top-1.5 right-1.5 inline-flex h-7 w-7 items-center justify-center rounded-lg bg-ink/75 text-white hover:bg-danger"
								>
									<Trash2 class="h-3.5 w-3.5" aria-hidden="true" />
								</button>
							{/if}
						</div>
					{/each}
				</div>
			{/if}

			{#if selectedFeature.properties.submission_status === 'draft'}
				<div class="space-y-2 border-t border-border pt-3">
					<button
						type="button"
						onclick={() =>
							selectedFeature &&
							beginPinPlacementForSubmission(selectedFeature.properties.submission_id)}
						class="touch-target inline-flex w-full items-center justify-center gap-1.5 rounded-xl bg-brand px-4 text-xs font-semibold text-white hover:bg-brand-hover"
					>
						<Plus class="h-3.5 w-3.5" aria-hidden="true" />
						<span>Agregar otro punto</span>
					</button>

					<button
						type="button"
						onclick={() => startEditingSelectedFeature('edit_draft')}
						class="touch-target inline-flex w-full items-center justify-center gap-1.5 rounded-xl border border-border bg-canvas px-4 text-xs font-semibold text-ink hover:bg-surface-subtle"
					>
						<Pencil class="h-3.5 w-3.5" aria-hidden="true" />
						<span>Editar punto</span>
					</button>

					{#if confirmDeleteFeature}
						<div class="flex items-center justify-between gap-2 rounded-xl border border-danger-border bg-danger-soft px-3 py-2 text-xs">
							<span class="font-medium text-danger">¿Eliminar punto?</span>
							<div class="flex gap-1.5">
								<button
									type="button"
									onclick={handleDeleteFeature}
									class="rounded-lg bg-danger px-2.5 py-1 font-semibold text-white"
								>
									Eliminar
								</button>
								<button
									type="button"
									onclick={() => (confirmDeleteFeature = false)}
									class="rounded-lg border border-border bg-surface px-2.5 py-1 text-ink"
								>
									Cancelar
								</button>
							</div>
						</div>
					{:else}
						<button
							type="button"
							onclick={() => (confirmDeleteFeature = true)}
							class="w-full rounded-xl py-2 text-xs font-medium text-danger hover:bg-danger-soft"
						>
							Eliminar punto
						</button>
					{/if}
				</div>
			{:else if session.isAdmin}
				<div class="space-y-2 border-t border-border pt-3">
					<button
						type="button"
						onclick={() => startEditingSelectedFeature('admin_edit')}
						class="touch-target inline-flex w-full items-center justify-center gap-1.5 rounded-xl bg-ink px-4 text-xs font-semibold text-white hover:bg-ink/90"
					>
						<Pencil class="h-3.5 w-3.5" aria-hidden="true" />
						<span>Editar punto (Admin)</span>
					</button>
				</div>
			{/if}

			<a
				href={`/encuestas/relevamiento?id=${encodeURIComponent(selectedFeature.properties.submission_id)}`}
				class="touch-target flex items-center justify-center gap-1.5 rounded-xl border border-border bg-canvas px-3 text-xs font-semibold text-ink hover:bg-surface-subtle"
			>
				<span>Abrir relevamiento completo</span>
				<ArrowRight class="h-3.5 w-3.5" aria-hidden="true" />
			</a>
		</div>
	{/if}
{/snippet}
