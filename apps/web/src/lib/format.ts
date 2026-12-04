import type {
	CaptureMethod,
	ParticipationMode,
	ProjectStatus,
	SubmissionParticipationMode,
	SubmissionStatus,
	UserRole
} from './types';

export const DEFAULT_MAP_CENTER: [number, number] = [-55.8569, -27.3334];
export const DEFAULT_MAP_ZOOM = 14;

export type BasemapId = 'vibrant' | 'streets' | 'satellite';

export const BASEMAPS: Record<
	BasemapId,
	{
		id: BasemapId;
		label: string;
		kind: 'vector' | 'raster';
		styleUrl?: string;
		tileUrl?: string;
		attribution: string;
	}
> = {
	vibrant: {
		id: 'vibrant',
		label: 'Mapa',
		kind: 'vector',
		styleUrl: 'https://tiles.openfreemap.org/styles/liberty',
		attribution: '© OpenFreeMap · © OpenStreetMap contributors'
	},
	streets: {
		id: 'streets',
		label: 'Calles',
		kind: 'raster',
		tileUrl: 'https://tile.openstreetmap.org/{z}/{x}/{y}.png',
		attribution: '© OpenStreetMap contributors'
	},
	satellite: {
		id: 'satellite',
		label: 'Satélite',
		kind: 'raster',
		tileUrl:
			'https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}',
		attribution: '© Esri, Maxar, Earthstar Geographics'
	}
};

export function roleLabel(role: UserRole): string {
	return role === 'admin' ? 'Administrador' : 'Facilitador';
}

export function statusLabel(status: ProjectStatus): string {
	switch (status) {
		case 'active':
			return 'Activo';
		case 'draft':
			return 'Borrador';
		case 'archived':
			return 'Archivado';
	}
}

export function statusBadgeClass(status: ProjectStatus): string {
	switch (status) {
		case 'active':
			return 'bg-brand-soft text-brand border-brand-border';
		case 'draft':
			return 'bg-accent-soft text-accent border-[#e7c9ae]';
		case 'archived':
			return 'bg-surface-subtle text-ink-muted border-border';
	}
}

export function submissionStatusLabel(status: SubmissionStatus): string {
	switch (status) {
		case 'draft':
			return 'Borrador';
		case 'finalized':
			return 'Finalizado';
		case 'reviewed':
			return 'Revisado';
		case 'archived':
			return 'Archivado';
	}
}

export function submissionBadgeClass(status: SubmissionStatus): string {
	switch (status) {
		case 'finalized':
		case 'reviewed':
			return 'bg-brand-soft text-brand border-brand-border';
		case 'draft':
			return 'bg-accent-soft text-accent border-[#e7c9ae]';
		case 'archived':
			return 'bg-surface-subtle text-ink-muted border-border';
	}
}

export function captureMethodLabel(method: CaptureMethod): string {
	switch (method) {
		case 'gps':
			return 'GPS';
		case 'gps_adjusted':
			return 'GPS ajustado';
		case 'manual':
			return 'Ubicación manual';
	}
}

export function participationModeLabel(mode: SubmissionParticipationMode): string {
	return mode === 'voluntary' ? 'Con datos voluntarios' : 'Anónimo';
}

export function modeLabel(mode?: ParticipationMode): string {
	switch (mode) {
		case 'survey_only':
			return 'Solo encuesta';
		case 'map_only':
			return 'Solo mapa';
		default:
			return 'Encuesta y mapa';
	}
}

export function submissionDisplayName(code: string, label?: string | null): string {
	const clean = label?.trim();
	return clean ? `${code} · ${clean}` : code;
}

export function formatDate(iso: string): string {
	const d = new Date(iso);
	if (Number.isNaN(d.getTime())) return iso;
	return new Intl.DateTimeFormat('es-PY', {
		dateStyle: 'medium'
	}).format(d);
}

export function formatDateTime(iso: string): string {
	const d = new Date(iso);
	if (Number.isNaN(d.getTime())) return iso;
	return new Intl.DateTimeFormat('es-PY', {
		dateStyle: 'medium',
		timeStyle: 'short'
	}).format(d);
}
