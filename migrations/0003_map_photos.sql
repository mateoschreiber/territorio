-- Territorio: Fase 3 — Categorías de marcadores, puntos PostGIS y fotografías privadas
-- Garantiza aislamiento por proyecto mediante FKs compuestas (id, project_id).

ALTER TABLE submissions
    ADD CONSTRAINT uq_submissions_id_project UNIQUE (id, project_id);

CREATE TABLE marker_types (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    slug TEXT NOT NULL,
    label TEXT NOT NULL,
    icon TEXT NOT NULL DEFAULT 'map-pin',
    color TEXT NOT NULL CHECK (color ~ '^#[0-9A-Fa-f]{6}$'),
    sort_order INT NOT NULL DEFAULT 0,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    require_photo BOOLEAN NOT NULL DEFAULT FALSE,
    require_comment BOOLEAN NOT NULL DEFAULT FALSE,
    max_photos INT NOT NULL DEFAULT 5 CHECK (max_photos BETWEEN 0 AND 10),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (id, project_id),
    UNIQUE (project_id, slug),
    CONSTRAINT marker_types_label_len CHECK (char_length(trim(label)) BETWEEN 1 AND 80)
);

CREATE INDEX idx_marker_types_project_order
    ON marker_types (project_id, active, sort_order, label);

CREATE TABLE geo_features (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    submission_id UUID NOT NULL,
    marker_type_id UUID NOT NULL,
    category_snapshot JSONB NOT NULL,
    geom geometry(Point, 4326) NOT NULL,
    capture_method TEXT NOT NULL CHECK (capture_method IN ('gps', 'gps_adjusted', 'manual')),
    accuracy_m DOUBLE PRECISION CHECK (accuracy_m IS NULL OR (accuracy_m >= 0 AND accuracy_m <= 10000)),
    original_fix geometry(Point, 4326),
    comment TEXT NOT NULL DEFAULT '',
    revision INT NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_by UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (submission_id, project_id) REFERENCES submissions(id, project_id) ON DELETE CASCADE,
    FOREIGN KEY (marker_type_id, project_id) REFERENCES marker_types(id, project_id) ON DELETE RESTRICT,
    CONSTRAINT geo_features_manual_no_accuracy CHECK (capture_method <> 'manual' OR accuracy_m IS NULL),
    CONSTRAINT geo_features_adjusted_has_orig CHECK (capture_method <> 'gps_adjusted' OR original_fix IS NOT NULL),
    CONSTRAINT geo_features_comment_len CHECK (char_length(comment) <= 1000)
);

CREATE INDEX idx_geo_features_geom ON geo_features USING GIST (geom);
CREATE INDEX idx_geo_features_project_cat ON geo_features (project_id, marker_type_id);
CREATE INDEX idx_geo_features_project_sub ON geo_features (project_id, submission_id);

CREATE TABLE files (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    uploaded_by UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    mime_type TEXT NOT NULL CHECK (mime_type IN ('image/jpeg', 'image/webp')),
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0 AND size_bytes <= 15728640),
    width INT NOT NULL CHECK (width > 0),
    height INT NOT NULL CHECK (height > 0),
    storage_key TEXT NOT NULL UNIQUE,
    thumb_key TEXT NOT NULL UNIQUE,
    sha256 TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (id, project_id)
);

CREATE INDEX idx_files_project_created ON files (project_id, created_at DESC);

CREATE TABLE feature_files (
    feature_id UUID NOT NULL REFERENCES geo_features(id) ON DELETE CASCADE,
    file_id UUID NOT NULL,
    project_id UUID NOT NULL,
    sort_order INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (feature_id, file_id),
    FOREIGN KEY (file_id, project_id) REFERENCES files(id, project_id) ON DELETE CASCADE
);

CREATE INDEX idx_feature_files_file ON feature_files (file_id);

CREATE TABLE response_files (
    submission_id UUID NOT NULL,
    file_id UUID NOT NULL,
    project_id UUID NOT NULL,
    question_id TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (submission_id, file_id),
    FOREIGN KEY (submission_id, project_id) REFERENCES submissions(id, project_id) ON DELETE CASCADE,
    FOREIGN KEY (file_id, project_id) REFERENCES files(id, project_id) ON DELETE CASCADE
);

CREATE INDEX idx_response_files_file ON response_files (file_id);
