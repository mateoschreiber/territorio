import type {
	AuthUser,
	CaptureMethod,
	DeleteUserResult,
	FeatureCollectionResponse,
	FileSummaryDto,
	FormDetailResponse,
	FormListItemDto,
	FormSchema,
	FormVersionDto,
	GeoFeature,
	MarkerTypeDto,
	ProjectConfig,
	ProjectDto,
	ProjectMemberDto,
	ProjectStatus,
	ProjectSummaryResponse,
	SubmissionDetailResponse,
	SubmissionListItemDto,
	SubmissionParticipationMode,
	SubmissionStatus,
	UserDto,
	UserRole,
	VoluntaryData
} from './types';

export class ApiClientError extends Error {
	status: number;
	code: string;
	details?: Record<string, unknown>;

	constructor(status: number, code: string, message: string, details?: Record<string, unknown>) {
		super(message);
		this.status = status;
		this.code = code;
		this.details = details;
	}
}

let unauthorizedHandler: (() => void) | null = null;

export function setUnauthorizedHandler(handler: () => void): void {
	unauthorizedHandler = handler;
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
	const headers = new Headers(init.headers);
	const isFormData = typeof FormData !== 'undefined' && init.body instanceof FormData;
	if (init.body !== undefined && !isFormData && !headers.has('Content-Type')) {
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
		if (res.status === 401 && path !== '/auth/login' && path !== '/auth/me') {
			unauthorizedHandler?.();
		}
		const code = body?.error?.code ?? 'http_error';
		const message =
			body?.error?.message ?? `Error de servidor (${res.status}). Intenta nuevamente.`;
		const details = body?.error?.details;
		throw new ApiClientError(res.status, code, message, details);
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
		summary: (projectId: string) =>
			request<ProjectSummaryResponse>(`/projects/${projectId}/summary`),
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
	},
	forms: {
		list: (projectId: string) => request<{ forms: FormListItemDto[] }>(`/projects/${projectId}/forms`),
		get: (projectId: string, formId: string) =>
			request<FormDetailResponse>(`/projects/${projectId}/forms/${formId}`),
		create: (
			projectId: string,
			payload: { title?: string; description?: string }
		) =>
			request<FormDetailResponse>(`/projects/${projectId}/forms`, {
				method: 'POST',
				body: JSON.stringify(payload)
			}),
		createVersion: (projectId: string, formId: string, sourceVersionId?: string) =>
			request<FormVersionDto>(`/projects/${projectId}/forms/${formId}/versions`, {
				method: 'POST',
				body: JSON.stringify(sourceVersionId ? { source_version_id: sourceVersionId } : {})
			}),
		updateVersion: (
			projectId: string,
			formId: string,
			versionId: string,
			payload: {
				title?: string;
				description?: string;
				schema_json?: FormSchema;
				ui_json?: Record<string, unknown>;
			}
		) =>
			request<FormVersionDto>(
				`/projects/${projectId}/forms/${formId}/versions/${versionId}`,
				{
					method: 'PATCH',
					body: JSON.stringify(payload)
				}
			),
		publishVersion: (projectId: string, formId: string, versionId: string) =>
			request<FormVersionDto>(
				`/projects/${projectId}/forms/${formId}/versions/${versionId}/publish`,
				{ method: 'POST' }
			)
	},
	submissions: {
		list: (projectId: string, status?: SubmissionStatus | '', limit = 50, offset = 0) => {
			const params = new URLSearchParams({ limit: String(limit), offset: String(offset) });
			if (status) params.set('status', status);
			return request<{ submissions: SubmissionListItemDto[]; limit: number; offset: number }>(
				`/projects/${projectId}/submissions?${params.toString()}`
			);
		},
		get: (projectId: string, submissionId: string) =>
			request<SubmissionDetailResponse>(`/projects/${projectId}/submissions/${submissionId}`),
		create: (
			projectId: string,
			payload: {
				id?: string;
				label?: string;
				participation_mode?: SubmissionParticipationMode;
				form_version_id?: string;
			}
		) =>
			request<SubmissionDetailResponse>(`/projects/${projectId}/submissions`, {
				method: 'POST',
				body: JSON.stringify(payload)
			}),
		updateMeta: (
			projectId: string,
			submissionId: string,
			payload: { label?: string; participation_mode?: SubmissionParticipationMode }
		) =>
			request<SubmissionDetailResponse>(`/projects/${projectId}/submissions/${submissionId}`, {
				method: 'PATCH',
				body: JSON.stringify(payload)
			}),
		upsert: (
			projectId: string,
			submissionId: string,
			payload: {
				form_version_id: string;
				participation_mode: SubmissionParticipationMode;
				started: boolean;
				label?: string;
				answers: Record<string, unknown>;
				voluntary_data?: VoluntaryData | null;
				expected_revision?: number;
			}
		) =>
			request<SubmissionDetailResponse>(`/projects/${projectId}/submissions/${submissionId}`, {
				method: 'PUT',
				body: JSON.stringify(payload)
			}),
		finalize: (projectId: string, submissionId: string, expectedRevision: number) =>
			request<SubmissionDetailResponse>(
				`/projects/${projectId}/submissions/${submissionId}/finalize`,
				{
					method: 'POST',
					body: JSON.stringify({ expected_revision: expectedRevision })
				}
			),
		adminEdit: (
			projectId: string,
			submissionId: string,
			payload: {
				answers: Record<string, unknown>;
				reason: string;
				status?: 'finalized' | 'reviewed' | 'archived';
				expected_revision?: number;
			}
		) =>
			request<SubmissionDetailResponse>(
				`/projects/${projectId}/submissions/${submissionId}/admin-edit`,
				{
					method: 'PATCH',
					body: JSON.stringify(payload)
				}
			),
		remove: (projectId: string, submissionId: string) =>
			request<{ ok: boolean; id: string; deleted_features: number; deleted_files: number }>(
				`/projects/${projectId}/submissions/${submissionId}`,
				{ method: 'DELETE' }
			),
		purge: (projectId: string) =>
			request<{
				ok: boolean;
				deleted_submissions: number;
				deleted_features: number;
				deleted_files: number;
			}>(`/projects/${projectId}/submissions/purge`, {
				method: 'POST',
				body: JSON.stringify({ confirm: true })
			})
	},
	markerTypes: {
		list: (projectId: string) =>
			request<{ marker_types: MarkerTypeDto[] }>(`/projects/${projectId}/marker-types`),
		create: (
			projectId: string,
			payload: {
				label: string;
				color: string;
				icon?: string;
				sort_order?: number;
				require_photo?: boolean;
				require_comment?: boolean;
				max_photos?: number;
			}
		) =>
			request<{ marker_types: MarkerTypeDto[] }>(`/projects/${projectId}/marker-types`, {
				method: 'POST',
				body: JSON.stringify(payload)
			}),
		update: (
			projectId: string,
			mtId: string,
			payload: {
				label?: string;
				color?: string;
				icon?: string;
				sort_order?: number;
				active?: boolean;
				require_photo?: boolean;
				require_comment?: boolean;
				max_photos?: number;
			}
		) =>
			request<MarkerTypeDto>(`/projects/${projectId}/marker-types/${mtId}`, {
				method: 'PATCH',
				body: JSON.stringify(payload)
			}),
		remove: (projectId: string, mtId: string) =>
			request<{ action: 'deleted' | 'deactivated'; message: string; id: string }>(
				`/projects/${projectId}/marker-types/${mtId}`,
				{ method: 'DELETE' }
			)
	},
	features: {
		list: (
			projectId: string,
			params?: {
				bbox?: string;
				category?: string;
				submission_id?: string;
				status?: SubmissionStatus | '';
				limit?: number;
			}
		) => {
			const qs = new URLSearchParams();
			if (params?.bbox) qs.set('bbox', params.bbox);
			if (params?.category) qs.set('category', params.category);
			if (params?.submission_id) qs.set('submission_id', params.submission_id);
			if (params?.status) qs.set('status', params.status);
			if (params?.limit) qs.set('limit', String(params.limit));
			const queryStr = qs.toString();
			return request<FeatureCollectionResponse>(
				`/projects/${projectId}/features${queryStr ? `?${queryStr}` : ''}`
			);
		},
		upsert: (
			projectId: string,
			featureId: string,
			payload: {
				submission_id?: string | null;
				marker_type_id: string;
				lon: number;
				lat: number;
				capture_method: CaptureMethod;
				accuracy_m?: number | null;
				original_fix?: [number, number] | null;
				comment: string;
				expected_revision?: number;
			}
		) =>
			request<GeoFeature>(`/projects/${projectId}/features/${featureId}`, {
				method: 'PUT',
				body: JSON.stringify(payload)
			}),
		adminEdit: (
			projectId: string,
			featureId: string,
			payload: {
				marker_type_id?: string;
				lon?: number;
				lat?: number;
				comment?: string;
				reason: string;
				expected_revision?: number;
			}
		) =>
			request<GeoFeature>(`/projects/${projectId}/features/${featureId}/admin-edit`, {
				method: 'PATCH',
				body: JSON.stringify(payload)
			}),
		remove: (projectId: string, featureId: string) =>
			request<{ ok: boolean; id: string }>(`/projects/${projectId}/features/${featureId}`, {
				method: 'DELETE'
			})
	},
	files: {
		uploadFeaturePhoto: (projectId: string, featureId: string, file: File) => {
			const fd = new FormData();
			fd.append('file', file);
			return request<FileSummaryDto>(`/projects/${projectId}/features/${featureId}/photos`, {
				method: 'POST',
				body: fd
			});
		},
		uploadResponseFile: (
			projectId: string,
			submissionId: string,
			questionId: string,
			file: File
		) => {
			const fd = new FormData();
			fd.append('question_id', questionId);
			fd.append('file', file);
			return request<FileSummaryDto>(
				`/projects/${projectId}/submissions/${submissionId}/files`,
				{
					method: 'POST',
					body: fd
				}
			);
		},
		remove: (projectId: string, fileId: string) =>
			request<{ ok: boolean; id: string }>(`/projects/${projectId}/files/${fileId}`, {
				method: 'DELETE'
			})
	},
	exports: {
		download: async (
			projectId: string,
			kind: 'xlsx' | 'csv_submissions' | 'csv_features' | 'geojson' | 'gpkg',
			includeDrafts = false
		): Promise<void> => {
			const qs = new URLSearchParams({ include_drafts: includeDrafts ? 'true' : 'false' });
			let subPath = 'geojson';
			let fallbackName = 'export.geojson';
			if (kind === 'xlsx') {
				subPath = 'xlsx';
				fallbackName = 'datos.xlsx';
			} else if (kind === 'csv_submissions') {
				subPath = 'csv';
				qs.set('dataset', 'submissions');
				fallbackName = 'encuestas.csv';
			} else if (kind === 'csv_features') {
				subPath = 'csv';
				qs.set('dataset', 'features');
				fallbackName = 'puntos.csv';
			} else if (kind === 'gpkg') {
				subPath = 'gpkg';
				fallbackName = 'territorio.gpkg';
			}

			let res: Response;
			try {
				res = await fetch(`/api/v1/projects/${projectId}/exports/${subPath}?${qs.toString()}`, {
					credentials: 'same-origin'
				});
			} catch {
				throw new ApiClientError(0, 'network_error', 'No se pudo conectar con el servidor.');
			}

			if (!res.ok) {
				if (res.status === 401) unauthorizedHandler?.();
				const body = await res.json().catch(() => null);
				throw new ApiClientError(
					res.status,
					body?.error?.code ?? 'export_error',
					body?.error?.message ?? `No se pudo generar la exportación (${res.status}).`
				);
			}

			const disp = res.headers.get('content-disposition') ?? '';
			const match = disp.match(/filename="([^"]+)"/);
			const filename = match?.[1] ?? fallbackName;

			const blob = await res.blob();
			const url = URL.createObjectURL(blob);
			const link = document.createElement('a');
			link.href = url;
			link.download = filename;
			document.body.appendChild(link);
			link.click();
			link.remove();
			setTimeout(() => URL.revokeObjectURL(url), 1000);
		}
	}
};
