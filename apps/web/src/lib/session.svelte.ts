import { api, ApiClientError, setUnauthorizedHandler } from './api';
import type { AuthUser, ProjectDto } from './types';

function projectStorageKey(userId: string): string {
	return `territorio_active_project_${userId}`;
}

function activeSubmissionKey(userId: string, projectId: string): string {
	return `territorio_active_submission_${userId}_${projectId}`;
}

class SessionStore {
	user = $state<AuthUser | null>(null);
	projects = $state<ProjectDto[]>([]);
	activeProjectId = $state<string | null>(null);
	activeSubmissionId = $state<string | null>(null);
	initialized = $state(false);
	loadingProjects = $state(false);
	loadError = $state<string | null>(null);

	constructor() {
		setUnauthorizedHandler(() => {
			this.clearLocalSession();
		});
	}

	get isAdmin(): boolean {
		return this.user?.role === 'admin';
	}

	get activeProject(): ProjectDto | null {
		if (!this.activeProjectId) return null;
		return this.projects.find((p) => p.id === this.activeProjectId) ?? null;
	}

	clearLocalSession(): void {
		this.user = null;
		this.projects = [];
		this.activeProjectId = null;
		this.activeSubmissionId = null;
		this.loadError = null;
	}

	async init(): Promise<void> {
		try {
			const res = await api.auth.me();
			this.user = res.user;
			await this.loadProjects();
		} catch (err) {
			if (err instanceof ApiClientError && err.status === 401) {
				this.clearLocalSession();
			} else if (err instanceof ApiClientError) {
				this.loadError = err.message;
			}
		} finally {
			this.initialized = true;
		}
	}

	async setAuthenticated(user: AuthUser): Promise<void> {
		this.user = user;
		this.initialized = true;
		this.loadError = null;
		await this.loadProjects();
	}

	async loadProjects(): Promise<void> {
		if (!this.user) {
			this.clearLocalSession();
			return;
		}
		this.loadingProjects = true;
		this.loadError = null;
		try {
			const res = await api.projects.list();
			this.projects = res.projects;
			const saved =
				typeof sessionStorage !== 'undefined'
					? sessionStorage.getItem(projectStorageKey(this.user.id))
					: null;
			if (saved && this.projects.some((p) => p.id === saved)) {
				this.activeProjectId = saved;
			} else {
				const preferred =
					this.projects.find((p) => p.status === 'active') ?? this.projects[0] ?? null;
				this.selectProject(preferred?.id ?? null);
			}
		} catch (err) {
			this.loadError =
				err instanceof ApiClientError ? err.message : 'No se pudieron cargar los proyectos.';
		} finally {
			this.loadingProjects = false;
		}
	}

	selectProject(projectId: string | null): void {
		this.activeProjectId = projectId;
		if (typeof sessionStorage !== 'undefined' && this.user) {
			const key = projectStorageKey(this.user.id);
			if (projectId) {
				sessionStorage.setItem(key, projectId);
				this.activeSubmissionId = sessionStorage.getItem(
					activeSubmissionKey(this.user.id, projectId)
				);
			} else {
				sessionStorage.removeItem(key);
				this.activeSubmissionId = null;
			}
		} else {
			this.activeSubmissionId = null;
		}
	}

	setActiveSubmission(submissionId: string | null): void {
		this.activeSubmissionId = submissionId;
		if (typeof sessionStorage !== 'undefined' && this.user && this.activeProjectId) {
			const key = activeSubmissionKey(this.user.id, this.activeProjectId);
			if (submissionId) {
				sessionStorage.setItem(key, submissionId);
			} else {
				sessionStorage.removeItem(key);
			}
		}
	}

	async logout(): Promise<void> {
		const uid = this.user?.id;
		try {
			await api.auth.logout();
		} finally {
			if (typeof sessionStorage !== 'undefined' && uid) {
				sessionStorage.removeItem(projectStorageKey(uid));
			}
			this.clearLocalSession();
		}
	}
}

export const session = new SessionStore();
