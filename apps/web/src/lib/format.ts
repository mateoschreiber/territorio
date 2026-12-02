import type { ParticipationMode, ProjectStatus, UserRole } from './types';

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

export function formatDate(iso: string): string {
	const d = new Date(iso);
	if (Number.isNaN(d.getTime())) return iso;
	return new Intl.DateTimeFormat('es-PY', {
		dateStyle: 'medium'
	}).format(d);
}
