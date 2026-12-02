export type UserRole = 'admin' | 'facilitator';
export type ProjectStatus = 'draft' | 'active' | 'archived';
export type ParticipationMode = 'both' | 'survey_only' | 'map_only';

export interface AuthUser {
	id: string;
	login: string;
	display_name: string;
	role: UserRole;
	active: boolean;
}

export interface UserDto {
	id: string;
	login: string;
	display_name: string;
	role: UserRole;
	active: boolean;
	project_count: number;
	created_at: string;
	updated_at: string;
}

export interface ProjectConfig {
	participation_mode?: ParticipationMode;
	allow_anonymous?: boolean;
	[key: string]: unknown;
}

export interface ProjectDto {
	id: string;
	name: string;
	description: string;
	status: ProjectStatus;
	config: ProjectConfig;
	member_count: number;
	archived_at: string | null;
	created_at: string;
	updated_at: string;
}

export interface ProjectMemberDto {
	user_id: string;
	login: string;
	display_name: string;
	role: UserRole;
	active: boolean;
	assigned_at: string;
}

export interface DeleteUserResult {
	action: 'deleted' | 'deactivated';
	message: string;
	id: string;
	user?: UserDto;
}
