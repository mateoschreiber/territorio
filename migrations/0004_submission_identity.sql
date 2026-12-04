-- Territorio: Identificación legible de relevamientos (código correlativo por proyecto + etiqueta opcional)

ALTER TABLE submissions
    ADD COLUMN seq_number INT,
    ADD COLUMN label TEXT NOT NULL DEFAULT '';

WITH numbered AS (
    SELECT id, ROW_NUMBER() OVER (PARTITION BY project_id ORDER BY created_at ASC, id ASC) AS rn
    FROM submissions
)
UPDATE submissions s
SET seq_number = n.rn
FROM numbered n
WHERE s.id = n.id;

ALTER TABLE submissions
    ALTER COLUMN seq_number SET NOT NULL,
    ADD CONSTRAINT submissions_seq_positive CHECK (seq_number >= 1),
    ADD CONSTRAINT submissions_label_len CHECK (char_length(label) <= 120),
    ADD CONSTRAINT uq_submissions_project_seq UNIQUE (project_id, seq_number);
