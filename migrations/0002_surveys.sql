-- Territorio: Fase 2 — Encuestas versionadas y relevamientos
-- Aislamiento multiproyecto reforzado con FKs compuestas (id, project_id).

CREATE TABLE forms (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_by UUID REFERENCES users(id) ON DELETE RESTRICT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (id, project_id),
    CONSTRAINT forms_title_len CHECK (char_length(trim(title)) BETWEEN 2 AND 160)
);

CREATE INDEX idx_forms_project_created ON forms (project_id, created_at DESC);

CREATE TABLE form_versions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    form_id UUID NOT NULL,
    project_id UUID NOT NULL,
    version_number INT NOT NULL CHECK (version_number >= 1),
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'published')),
    schema_json JSONB NOT NULL,
    ui_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    published_at TIMESTAMPTZ,
    published_by UUID REFERENCES users(id) ON DELETE RESTRICT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (form_id, project_id) REFERENCES forms(id, project_id) ON DELETE CASCADE,
    UNIQUE (form_id, version_number),
    UNIQUE (id, project_id)
);

-- Solo un borrador abierto por formulario a la vez.
CREATE UNIQUE INDEX idx_form_versions_one_draft ON form_versions (form_id) WHERE status = 'draft';
CREATE INDEX idx_form_versions_project_status ON form_versions (project_id, status, published_at DESC);

CREATE TABLE submissions (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    facilitator_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    participation_mode TEXT NOT NULL DEFAULT 'anonymous' CHECK (participation_mode IN ('anonymous', 'voluntary')),
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'finalized', 'reviewed', 'archived')),
    revision INT NOT NULL DEFAULT 1 CHECK (revision >= 1),
    finalized_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_submissions_project_status_updated ON submissions (project_id, status, updated_at DESC);
CREATE INDEX idx_submissions_project_facilitator ON submissions (project_id, facilitator_id, status);

CREATE TABLE respondent_data (
    submission_id UUID PRIMARY KEY REFERENCES submissions(id) ON DELETE CASCADE,
    voluntary_data JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE survey_responses (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    submission_id UUID NOT NULL UNIQUE REFERENCES submissions(id) ON DELETE CASCADE,
    project_id UUID NOT NULL,
    form_version_id UUID NOT NULL,
    started BOOLEAN NOT NULL DEFAULT FALSE,
    answers JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (form_version_id, project_id) REFERENCES form_versions(id, project_id) ON DELETE RESTRICT
);

CREATE INDEX idx_survey_responses_project_version ON survey_responses (project_id, form_version_id);
