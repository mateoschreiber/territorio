import type {
	AuthUser,
	DeleteUserResult,
	ProjectConfig,
	ProjectDto,
	ProjectMemberDto,
	ProjectStatus,
	UserDto,
	UserRole
} from './types';

export class ApiClientError extends Error {
	status: number;
	code: string;

	constructor(status: number, code: string, message: string) {
		super(message);
		this.status = status;
		this.code = code;
	}
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
	const headers = new Headers(init.headers);
	if (init.body !== undefined && !headers.has('Content-Type')) {
		headers.set('Content-Type', 'application/json');
	}

	let res: Response;
	try {
		res = await fetch(`/api/v1${path}`, {
			...init,
			credentials: 'same-origin',
			headers
		});
	} catch {
		throw new ApiClientError(0, 'network_error', 'No se pudo conectar con el servidor.');
	}

	const isJson = res.headers.get('content-type')?.includes('application/json');
	const body = isJson ? await res.json().catch(() => null) : null;

	if (!res.ok) {
		const code = body?.error?.code ?? 'http_error';
		const message =
			body?.error?.message ?? `Error de servidor (${res.status}). Intenta nuevamente.`;
		throw new ApiClientError(res.status, code, message);
	}

	return body as T;
}

export const api = {
	auth: {
		me: () => request<{ user: AuthUser }>('/auth/me'),
		login: (login: string, password: string) =>
			request<{ user: AuthUser }>('/auth/login', {
				method: 'POST',
				body: JSON.stringify({ login, password })
			}),
		logout: () => request<{ ok: boolean }>('/auth/logout', { method: 'POST' })
	},
	users: {
		list: () => request<{ users: UserDto[] }>('/users'),
		create: (payload: {
			login: string;
			display_name: string;
			password: string;
			role: UserRole;
			active: boolean;
		}) => request<UserDto>('/users', { method: 'POST', body: JSON.stringify(payload) }),
		update: (
			id: string,
			payload: { login?: string; display_name?: string; role?: UserRole; active?: boolean }
		) => request<UserDto>(`/users/${id}`, { method: 'PATCH', body: JSON.stringify(payload) }),
		resetPassword: (id: string, password: string) =>
			request<{ ok: boolean; message: string }>(`/users/${id}/reset-password`, {
				method: 'POST',
				body: JSON.stringify({ password })
			}),
		remove: (id: string) => request<DeleteUserResult>(`/users/${id}`, { method: 'DELETE' })
	},
	projects: {
		list: (status?: ProjectStatus | '') => {
			const qs = status ? `?status=${encodeURIComponent(status)}` : '';
			return request<{ projects: ProjectDto[] }>(`/projects${qs}`);
		},
		create: (payload: {
			name: string;
			description: string;
			status: ProjectStatus;
			config: ProjectConfig;
		}) => request<ProjectDto>('/projects', { method: 'POST', body: JSON.stringify(payload) }),
		update: (
			id: string,
			payload: {
				name?: string;
				description?: string;
				status?: ProjectStatus;
				config?: ProjectConfig;
			}
		) =>
			request<ProjectDto>(`/projects/${id}`, {
				method: 'PATCH',
				body: JSON.stringify(payload)
			}),
		archive: (id: string) =>
			request<ProjectDto>(`/projects/${id}/archive`, { method: 'POST' }),
		clone: (id: string, name?: string) =>
			request<ProjectDto>(`/projects/${id}/clone`, {
				method: 'POST',
				body: JSON.stringify(name ? { name } : {})
			}),
		members: {
			list: (projectId: string) =>
				request<{ project_id: string; members: ProjectMemberDto[] }>(
					`/projects/${projectId}/members`
				),
			add: (projectId: string, userId: string) =>
				request<{ project_id: string; members: ProjectMemberDto[] }>(
					`/projects/${projectId}/members`,
					{
						method: 'POST',
						body: JSON.stringify({ user_id: userId })
					}
				),
			remove: (projectId: string, userId: string) =>
				request<{ project_id: string; members: ProjectMemberDto[] }>(
					`/projects/${projectId}/members/${userId}`,
					{ method: 'DELETE' }
				)
		}
	}
};
