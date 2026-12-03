export type UserRole = 'admin' | 'facilitator';
export type ProjectStatus = 'draft' | 'active' | 'archived';
export type ParticipationMode = 'both' | 'survey_only' | 'map_only';
export type SubmissionParticipationMode = 'anonymous' | 'voluntary';
export type SubmissionStatus = 'draft' | 'finalized' | 'reviewed' | 'archived';
export type FormVersionStatus = 'draft' | 'published';

export type QuestionType =
	| 'single_choice'
	| 'multi_choice'
	| 'boolean'
	| 'short_text'
	| 'long_text'
	| 'number'
	| 'scale'
	| 'select'
	| 'file';

export type ConditionOperator = 'eq' | 'ne' | 'includes';

export interface ConditionRule {
	question_id: string;
	operator: ConditionOperator;
	value: unknown;
}

export interface QuestionOption {
	id: string;
	label: string;
}

export interface FormQuestion {
	id: string;
	label: string;
	help_text?: string | null;
	question_type: QuestionType;
	required: boolean;
	options?: QuestionOption[];
	allow_other?: boolean;
	scale_min?: number | null;
	scale_max?: number | null;
	scale_min_label?: string | null;
	scale_max_label?: string | null;
	min_value?: number | null;
	max_value?: number | null;
	condition?: ConditionRule | null;
}

export interface FormSection {
	id: string;
	title: string;
	description?: string | null;
	questions: FormQuestion[];
}

export interface FormSchema {
	sections: FormSection[];
}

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
	voluntary_fields?: string[];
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

export interface FormVersionSummaryDto {
	id: string;
	version_number: number;
	status: FormVersionStatus;
	published_at: string | null;
	updated_at: string;
}

export interface FormListItemDto {
	id: string;
	project_id: string;
	title: string;
	description: string;
	published_version: FormVersionSummaryDto | null;
	draft_version: FormVersionSummaryDto | null;
	created_at: string;
	updated_at: string;
}

export interface FormHeaderDto {
	id: string;
	project_id: string;
	title: string;
	description: string;
	created_at: string;
	updated_at: string;
}

export interface FormVersionDto {
	id: string;
	form_id: string;
	project_id: string;
	version_number: number;
	status: FormVersionStatus;
	schema_json: FormSchema;
	ui_json: Record<string, unknown>;
	published_at: string | null;
	created_at: string;
	updated_at: string;
}

export interface FormDetailResponse {
	form: FormHeaderDto;
	versions: FormVersionDto[];
}

export interface VoluntaryData {
	nombre_o_alias?: string;
	contacto?: string;
	referencia_barrial?: string;
}

export interface SubmissionListItemDto {
	id: string;
	project_id: string;
	facilitator_id: string;
	facilitator_name: string;
	participation_mode: SubmissionParticipationMode;
	status: SubmissionStatus;
	revision: number;
	form_version_id: string;
	form_title: string;
	version_number: number;
	started: boolean;
	finalized_at: string | null;
	created_at: string;
	updated_at: string;
}

export interface SubmissionDetailResponse {
	submission: {
		id: string;
		project_id: string;
		facilitator_id: string;
		facilitator_name: string;
		participation_mode: SubmissionParticipationMode;
		status: SubmissionStatus;
		revision: number;
		finalized_at: string | null;
		created_at: string;
		updated_at: string;
	};
	survey_response: {
		id: string;
		form_version_id: string;
		started: boolean;
		answers: Record<string, unknown>;
		updated_at: string;
	};
	form_version: {
		id: string;
		form_id: string;
		form_title: string;
		version_number: number;
		schema_json: FormSchema;
		ui_json: Record<string, unknown>;
	};
	voluntary_data?: VoluntaryData | null;
}
