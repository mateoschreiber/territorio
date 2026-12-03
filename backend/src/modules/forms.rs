use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::FromRow;
use std::collections::HashSet;
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::modules::audit::record_audit;
use crate::modules::auth::{AdminUser, AuthUser};
use crate::modules::projects::ensure_project_access;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QuestionType {
    SingleChoice,
    MultiChoice,
    Boolean,
    ShortText,
    LongText,
    Number,
    Scale,
    Select,
    File,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConditionOperator {
    Eq,
    Ne,
    Includes,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConditionRule {
    pub question_id: String,
    pub operator: ConditionOperator,
    pub value: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuestionOption {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FormQuestion {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help_text: Option<String>,
    pub question_type: QuestionType,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<QuestionOption>,
    #[serde(default)]
    pub allow_other: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_min: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_max: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_min_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_max_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<ConditionRule>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FormSection {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub questions: Vec<FormQuestion>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct FormSchema {
    #[serde(default)]
    pub sections: Vec<FormSection>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FieldValidationError {
    pub question_id: String,
    pub message: String,
}

#[derive(Serialize)]
pub struct FormVersionSummaryDto {
    pub id: Uuid,
    pub version_number: i32,
    pub status: String,
    pub published_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct FormListItemDto {
    pub id: Uuid,
    pub project_id: Uuid,
    pub title: String,
    pub description: String,
    pub published_version: Option<FormVersionSummaryDto>,
    pub draft_version: Option<FormVersionSummaryDto>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct FormsListResponse {
    pub forms: Vec<FormListItemDto>,
}

#[derive(Serialize, FromRow)]
pub struct FormVersionDto {
    pub id: Uuid,
    pub form_id: Uuid,
    pub project_id: Uuid,
    pub version_number: i32,
    pub status: String,
    pub schema_json: Value,
    pub ui_json: Value,
    pub published_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize, FromRow)]
pub struct FormHeaderRow {
    pub id: Uuid,
    pub project_id: Uuid,
    pub title: String,
    pub description: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct FormDetailResponse {
    pub form: FormHeaderRow,
    pub versions: Vec<FormVersionDto>,
}

#[derive(Deserialize)]
pub struct CreateFormRequest {
    pub title: Option<String>,
    #[serde(default)]
    pub description: String,
    pub template: Option<String>,
}

#[derive(Deserialize, Default)]
pub struct CreateVersionRequest {
    pub source_version_id: Option<Uuid>,
}

#[derive(Deserialize)]
pub struct UpdateFormVersionRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub schema_json: Option<Value>,
    pub ui_json: Option<Value>,
}

fn validate_semantic_id(id: &str, kind: &str) -> Result<(), AppError> {
    let valid = id.len() >= 2
        && id.len() <= 64
        && id.as_bytes()[0].is_ascii_lowercase()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if !valid || id == "__other__" || id.ends_with("__other") {
        return Err(AppError::unprocessable(
            "invalid_schema_id",
            format!(
                "El identificador de {kind} '{id}' debe usar 2–64 caracteres [a-z0-9_-], iniciar con letra y no terminar en '__other'."
            ),
        ));
    }
    Ok(())
}

pub fn validate_form_schema(schema: &FormSchema, for_publish: bool) -> Result<(), AppError> {
    if for_publish && schema.sections.is_empty() {
        return Err(AppError::unprocessable(
            "empty_form_schema",
            "El formulario debe tener al menos una sección antes de publicarse.",
        ));
    }

    let mut section_ids = HashSet::new();
    let mut seen_questions = HashSet::new();
    let mut total_questions = 0usize;

    for section in &schema.sections {
        validate_semantic_id(&section.id, "sección")?;
        if !section_ids.insert(section.id.as_str()) {
            return Err(AppError::unprocessable(
                "duplicate_section_id",
                format!("ID de sección duplicado: '{}'.", section.id),
            ));
        }
        if section.title.trim().is_empty() || section.title.chars().count() > 160 {
            return Err(AppError::unprocessable(
                "invalid_section_title",
                "Cada sección debe tener un título de 1 a 160 caracteres.",
            ));
        }

        for q in &section.questions {
            total_questions += 1;
            validate_semantic_id(&q.id, "pregunta")?;
            if !seen_questions.insert(q.id.as_str()) {
                return Err(AppError::unprocessable(
                    "duplicate_question_id",
                    format!("ID de pregunta duplicado: '{}'.", q.id),
                ));
            }
            if q.label.trim().is_empty() || q.label.chars().count() > 300 {
                return Err(AppError::unprocessable(
                    "invalid_question_label",
                    format!(
                        "La pregunta '{}' debe tener un enunciado de 1 a 300 caracteres.",
                        q.id
                    ),
                ));
            }

            if matches!(
                q.question_type,
                QuestionType::SingleChoice | QuestionType::MultiChoice | QuestionType::Select
            ) {
                let mut opt_ids = HashSet::new();
                for opt in &q.options {
                    validate_semantic_id(&opt.id, "opción")?;
                    if !opt_ids.insert(opt.id.as_str()) {
                        return Err(AppError::unprocessable(
                            "duplicate_option_id",
                            format!("Opción duplicada '{}' en pregunta '{}'.", opt.id, q.id),
                        ));
                    }
                    if opt.label.trim().is_empty() || opt.label.chars().count() > 200 {
                        return Err(AppError::unprocessable(
                            "invalid_option_label",
                            format!(
                                "Cada opción de '{}' debe tener etiqueta de 1 a 200 caracteres.",
                                q.id
                            ),
                        ));
                    }
                }
                if for_publish && q.options.len() < 2 {
                    return Err(AppError::unprocessable(
                        "insufficient_options",
                        format!(
                            "La pregunta '{}' necesita al menos 2 opciones para publicarse.",
                            q.id
                        ),
                    ));
                }
            }

            if q.question_type == QuestionType::Scale {
                let min = q.scale_min.unwrap_or(1);
                let max = q.scale_max.unwrap_or(5);
                if min >= max || (max - min) > 10 {
                    return Err(AppError::unprocessable(
                        "invalid_scale_bounds",
                        format!(
                            "La escala de '{}' debe tener mínimo < máximo y rango <= 10.",
                            q.id
                        ),
                    ));
                }
            }

            if let (Some(min), Some(max)) = (q.min_value, q.max_value) {
                if !min.is_finite() || !max.is_finite() || min > max {
                    return Err(AppError::unprocessable(
                        "invalid_number_bounds",
                        format!("Límites numéricos inválidos en '{}'.", q.id),
                    ));
                }
            }

            if let Some(cond) = &q.condition {
                if cond.question_id == q.id || !seen_questions.contains(cond.question_id.as_str()) {
                    return Err(AppError::unprocessable(
                        "invalid_condition_ref",
                        format!(
                            "La condición de '{}' debe referenciar una pregunta anterior válida ('{}').",
                            q.id, cond.question_id
                        ),
                    ));
                }
            }
        }
    }

    if for_publish && total_questions == 0 {
        return Err(AppError::unprocessable(
            "empty_form_schema",
            "El formulario debe contener al menos una pregunta antes de publicarse.",
        ));
    }

    Ok(())
}

pub fn is_question_visible(q: &FormQuestion, answers: &Map<String, Value>) -> bool {
    let Some(cond) = &q.condition else {
        return true;
    };
    let Some(target) = answers.get(&cond.question_id) else {
        return matches!(cond.operator, ConditionOperator::Ne);
    };
    match cond.operator {
        ConditionOperator::Eq => target == &cond.value,
        ConditionOperator::Ne => target != &cond.value,
        ConditionOperator::Includes => target
            .as_array()
            .map(|arr| arr.contains(&cond.value))
            .unwrap_or(false),
    }
}

fn is_non_empty_text(val: Option<&Value>, max_chars: usize) -> Result<bool, String> {
    match val {
        None | Some(Value::Null) => Ok(false),
        Some(Value::String(s)) => {
            if s.chars().count() > max_chars {
                Err(format!("Supera el máximo de {max_chars} caracteres."))
            } else {
                Ok(!s.trim().is_empty())
            }
        }
        Some(_) => Err("Se esperaba un texto.".to_string()),
    }
}

pub fn has_any_meaningful_answer(schema: &FormSchema, answers_val: &Value) -> bool {
    let Some(map) = answers_val.as_object() else {
        return false;
    };
    for sec in &schema.sections {
        for q in &sec.questions {
            if !is_question_visible(q, map) {
                continue;
            }
            if let Some(val) = map.get(&q.id) {
                let present = match q.question_type {
                    QuestionType::ShortText | QuestionType::LongText => {
                        val.as_str().map(|s| !s.trim().is_empty()).unwrap_or(false)
                    }
                    QuestionType::SingleChoice | QuestionType::Select => {
                        val.as_str().map(|s| !s.trim().is_empty()).unwrap_or(false)
                    }
                    QuestionType::MultiChoice | QuestionType::File => {
                        val.as_array().map(|a| !a.is_empty()).unwrap_or(false)
                    }
                    QuestionType::Boolean => val.is_boolean(),
                    QuestionType::Number | QuestionType::Scale => val.is_number(),
                };
                if present {
                    return true;
                }
            }
        }
    }
    false
}

pub fn validate_answers(
    schema: &FormSchema,
    answers_val: &Value,
    strict_required: bool,
) -> Result<(), Vec<FieldValidationError>> {
    let Some(map) = answers_val.as_object() else {
        return Err(vec![FieldValidationError {
            question_id: "_root".to_string(),
            message: "Las respuestas deben ser un objeto JSON.".to_string(),
        }]);
    };

    let mut errors = Vec::new();

    let mut allowed_keys = HashSet::new();
    for sec in &schema.sections {
        for q in &sec.questions {
            allowed_keys.insert(q.id.clone());
            if q.allow_other {
                allowed_keys.insert(format!("{}__other", q.id));
            }
        }
    }
    for (key, val) in map {
        if !allowed_keys.contains(key) {
            errors.push(FieldValidationError {
                question_id: key.clone(),
                message: "Clave de respuesta no permitida por el formulario.".to_string(),
            });
        } else if key.ends_with("__other") {
            if let Err(msg) = is_non_empty_text(Some(val), 300) {
                errors.push(FieldValidationError {
                    question_id: key.clone(),
                    message: msg,
                });
            }
        }
    }

    for sec in &schema.sections {
        for q in &sec.questions {
            if !is_question_visible(q, map) {
                continue;
            }
            let raw = map.get(&q.id);
            let other_key = format!("{}__other", q.id);
            let other_val = map.get(&other_key);

            let answered = match q.question_type {
                QuestionType::SingleChoice | QuestionType::Select => match raw {
                    None | Some(Value::Null) => false,
                    Some(Value::String(s)) if s.is_empty() => false,
                    Some(Value::String(s)) => {
                        let valid_opt = q.options.iter().any(|o| &o.id == s)
                            || (q.allow_other && s == "__other__");
                        if !valid_opt {
                            errors.push(FieldValidationError {
                                question_id: q.id.clone(),
                                message: "Opción seleccionada inválida.".to_string(),
                            });
                            false
                        } else if s == "__other__" && strict_required {
                            match is_non_empty_text(other_val, 300) {
                                Ok(true) => true,
                                Ok(false) => {
                                    errors.push(FieldValidationError {
                                        question_id: q.id.clone(),
                                        message: "Especifica el texto para la opción «Otros»."
                                            .to_string(),
                                    });
                                    false
                                }
                                Err(msg) => {
                                    errors.push(FieldValidationError {
                                        question_id: q.id.clone(),
                                        message: msg,
                                    });
                                    false
                                }
                            }
                        } else {
                            true
                        }
                    }
                    Some(_) => {
                        errors.push(FieldValidationError {
                            question_id: q.id.clone(),
                            message: "Formato inválido para selección única.".to_string(),
                        });
                        false
                    }
                },
                QuestionType::MultiChoice => match raw {
                    None | Some(Value::Null) => false,
                    Some(Value::Array(arr)) => {
                        let mut has_other = false;
                        let mut bad = false;
                        for item in arr {
                            let Some(s) = item.as_str() else {
                                bad = true;
                                break;
                            };
                            if s == "__other__" && q.allow_other {
                                has_other = true;
                            } else if !q.options.iter().any(|o| o.id == s) {
                                bad = true;
                                break;
                            }
                        }
                        if bad {
                            errors.push(FieldValidationError {
                                question_id: q.id.clone(),
                                message: "Una o más opciones seleccionadas no son válidas."
                                    .to_string(),
                            });
                            false
                        } else if has_other && strict_required {
                            match is_non_empty_text(other_val, 300) {
                                Ok(true) => !arr.is_empty(),
                                Ok(false) => {
                                    errors.push(FieldValidationError {
                                        question_id: q.id.clone(),
                                        message: "Especifica el texto para la opción «Otros»."
                                            .to_string(),
                                    });
                                    false
                                }
                                Err(msg) => {
                                    errors.push(FieldValidationError {
                                        question_id: q.id.clone(),
                                        message: msg,
                                    });
                                    false
                                }
                            }
                        } else {
                            !arr.is_empty()
                        }
                    }
                    Some(_) => {
                        errors.push(FieldValidationError {
                            question_id: q.id.clone(),
                            message: "Se esperaba una lista de opciones.".to_string(),
                        });
                        false
                    }
                },
                QuestionType::Boolean => match raw {
                    None | Some(Value::Null) => false,
                    Some(Value::Bool(_)) => true,
                    Some(_) => {
                        errors.push(FieldValidationError {
                            question_id: q.id.clone(),
                            message: "Se esperaba Sí o No.".to_string(),
                        });
                        false
                    }
                },
                QuestionType::ShortText => match is_non_empty_text(raw, 500) {
                    Ok(v) => v,
                    Err(msg) => {
                        errors.push(FieldValidationError {
                            question_id: q.id.clone(),
                            message: msg,
                        });
                        false
                    }
                },
                QuestionType::LongText => match is_non_empty_text(raw, 5000) {
                    Ok(v) => v,
                    Err(msg) => {
                        errors.push(FieldValidationError {
                            question_id: q.id.clone(),
                            message: msg,
                        });
                        false
                    }
                },
                QuestionType::Number => match raw {
                    None | Some(Value::Null) => false,
                    Some(Value::Number(n)) => {
                        if let Some(num) = n.as_f64().filter(|x| x.is_finite()) {
                            let min_ok = q.min_value.map(|m| num >= m).unwrap_or(true);
                            let max_ok = q.max_value.map(|m| num <= m).unwrap_or(true);
                            if !min_ok || !max_ok {
                                errors.push(FieldValidationError {
                                    question_id: q.id.clone(),
                                    message: "Número fuera del rango permitido.".to_string(),
                                });
                                false
                            } else {
                                true
                            }
                        } else {
                            errors.push(FieldValidationError {
                                question_id: q.id.clone(),
                                message: "Número inválido.".to_string(),
                            });
                            false
                        }
                    }
                    Some(_) => {
                        errors.push(FieldValidationError {
                            question_id: q.id.clone(),
                            message: "Se esperaba un valor numérico.".to_string(),
                        });
                        false
                    }
                },
                QuestionType::Scale => match raw {
                    None | Some(Value::Null) => false,
                    Some(Value::Number(n)) => {
                        let min = q.scale_min.unwrap_or(1);
                        let max = q.scale_max.unwrap_or(5);
                        if let Some(v) = n.as_i64() {
                            if v < min || v > max {
                                errors.push(FieldValidationError {
                                    question_id: q.id.clone(),
                                    message: format!("La escala debe estar entre {min} y {max}."),
                                });
                                false
                            } else {
                                true
                            }
                        } else {
                            errors.push(FieldValidationError {
                                question_id: q.id.clone(),
                                message: "La escala requiere un número entero.".to_string(),
                            });
                            false
                        }
                    }
                    Some(_) => {
                        errors.push(FieldValidationError {
                            question_id: q.id.clone(),
                            message: "Valor de escala inválido.".to_string(),
                        });
                        false
                    }
                },
                QuestionType::File => match raw {
                    None | Some(Value::Null) => false,
                    Some(Value::Array(arr)) => {
                        if arr.iter().all(|v| v.is_string()) {
                            !arr.is_empty()
                        } else {
                            errors.push(FieldValidationError {
                                question_id: q.id.clone(),
                                message: "Lista de adjuntos inválida.".to_string(),
                            });
                            false
                        }
                    }
                    Some(_) => {
                        errors.push(FieldValidationError {
                            question_id: q.id.clone(),
                            message: "Formato de adjuntos inválido.".to_string(),
                        });
                        false
                    }
                },
            };

            if strict_required && q.required && !answered {
                let already_reported = errors.iter().any(|e| e.question_id == q.id);
                if !already_reported {
                    errors.push(FieldValidationError {
                        question_id: q.id.clone(),
                        message: format!("La pregunta «{}» es obligatoria.", q.label),
                    });
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn opt(id: &str, label: &str) -> QuestionOption {
    QuestionOption {
        id: id.to_string(),
        label: label.to_string(),
    }
}

fn rangos_a() -> Vec<QuestionOption> {
    vec![
        opt("r_0_3", "0 a 3 años"),
        opt("r_4_8", "4 a 8 años"),
        opt("r_9_12", "9 a 12 años"),
        opt("r_13_18", "13 a 18 años"),
        opt("r_19_25", "19 a 25 años"),
        opt("r_26_35", "26 a 35 años"),
        opt("r_36_45", "36 a 45 años"),
        opt("r_46_55", "46 a 55 años"),
        opt("r_56_65", "56 a 65 años"),
        opt("r_66_75", "66 a 75 años"),
        opt("r_75_mas", "+75 años"),
    ]
}

fn base_question(id: &str, label: &str, qtype: QuestionType, required: bool) -> FormQuestion {
    FormQuestion {
        id: id.to_string(),
        label: label.to_string(),
        help_text: None,
        question_type: qtype,
        required,
        options: Vec::new(),
        allow_other: false,
        scale_min: None,
        scale_max: None,
        scale_min_label: None,
        scale_max_label: None,
        min_value: None,
        max_value: None,
        condition: None,
    }
}

pub fn villa_candida_template() -> FormSchema {
    let mut q1 = base_question(
        "zona_encuestado",
        "Zona del encuestado",
        QuestionType::SingleChoice,
        true,
    );
    q1.options = vec![
        opt(
            "vecino_inmediato",
            "Vecino inmediato (frente o hasta una cuadra)",
        ),
        opt("del_barrio", "Del barrio"),
        opt(
            "de_la_ciudad",
            "De la ciudad (no del barrio pero usa el espacio)",
        ),
    ];

    let mut q2 = base_question("genero", "Género", QuestionType::SingleChoice, false);
    q2.options = vec![opt("hombre", "Hombre"), opt("mujer", "Mujer")];

    let mut q3 = base_question(
        "edades_mujeres",
        "Edades mujeres del grupo familiar",
        QuestionType::MultiChoice,
        false,
    );
    q3.help_text = Some("Mide presencia de rangos en el grupo familiar.".to_string());
    q3.options = rangos_a();

    let mut q4 = base_question(
        "edades_varones",
        "Edades varones del grupo familiar",
        QuestionType::MultiChoice,
        false,
    );
    q4.help_text = Some("Mide presencia de rangos en el grupo familiar.".to_string());
    q4.options = rangos_a();

    let q5 = base_question(
        "conocimiento_construccion",
        "Conocimiento básico de construcción",
        QuestionType::Boolean,
        true,
    );
    let q6 = base_question(
        "conocimiento_jardineria",
        "Conocimiento básico de jardinería",
        QuestionType::Boolean,
        true,
    );
    let q7 = base_question(
        "interes_autoconstruccion",
        "Interés en autoconstrucción de equipamientos",
        QuestionType::Boolean,
        true,
    );

    let mut q8 = base_question(
        "tipo_uso",
        "Tipo de uso del espacio público",
        QuestionType::SingleChoice,
        false,
    );
    q8.options = vec![
        opt("pasivo", "Pasivo (estancia, contemplación, tereré, charla)"),
        opt(
            "activo",
            "Activo (actividad física, caminata, deporte, ejercicio)",
        ),
    ];

    let mut q9 = base_question(
        "frecuencia_visita",
        "Frecuencia de visita",
        QuestionType::SingleChoice,
        true,
    );
    q9.options = vec![
        opt("todos_los_dias", "Todos los días"),
        opt("dia_por_medio", "Día de por medio"),
        opt("fines_de_semana", "Fines de semana"),
        opt("ocasionalmente", "Muy ocasionalmente"),
    ];

    let mut q10 = base_question(
        "horario_visita",
        "Horario de visita",
        QuestionType::MultiChoice,
        true,
    );
    q10.options = vec![
        opt("primera_manana", "Primera hora de mañana"),
        opt("manana", "Mañana"),
        opt("siesta", "Siesta"),
        opt("tardecita", "Tardecita"),
        opt("noche", "Noche"),
        opt("toda_hora", "A toda hora"),
    ];

    let mut q11 = base_question(
        "equipamiento_esencial",
        "Equipamiento que no debería faltar",
        QuestionType::MultiChoice,
        true,
    );
    q11.allow_other = true;
    q11.options = vec![
        opt("bancos", "Bancos"),
        opt("bebederos", "Bebederos"),
        opt("sombras_pergolas", "Zonas de sombra / pérgolas"),
        opt("basureros", "Basureros"),
        opt("gimnasio", "Gimnasio al aire libre"),
        opt("parque_infantil", "Parque infantil"),
        opt("huerto", "Huerto"),
        opt("kioskos", "Casillas para pequeños kioskos"),
        opt("banos", "Baños"),
        opt("anfiteatro", "Anfiteatro al aire libre"),
        opt("cerco_infantil", "Cerco perimetral infantil"),
        opt("parrillas", "Parrillas"),
    ];

    let mut q12 = base_question(
        "seguridad_sector",
        "Seguridad del sector",
        QuestionType::Scale,
        true,
    );
    q12.scale_min = Some(1);
    q12.scale_max = Some(5);
    q12.scale_min_label = Some("Nada seguro".to_string());
    q12.scale_max_label = Some("Muy seguro".to_string());

    let mut q13 = base_question(
        "iluminacion_zona",
        "Iluminación de la zona",
        QuestionType::Scale,
        true,
    );
    q13.scale_min = Some(1);
    q13.scale_max = Some(5);
    q13.scale_min_label = Some("Muy oscuro".to_string());
    q13.scale_max_label = Some("Bien iluminado".to_string());

    let mut q14 = base_question(
        "valor_vegetacion",
        "Valor de vegetación existente",
        QuestionType::Scale,
        true,
    );
    q14.scale_min = Some(1);
    q14.scale_max = Some(5);
    q14.scale_min_label = Some("Nada valiosa".to_string());
    q14.scale_max_label = Some("Muy valiosa".to_string());

    let mut q15 = base_question(
        "vegetacion_preferida",
        "Vegetación preferida",
        QuestionType::MultiChoice,
        true,
    );
    q15.options = vec![
        opt("arboles_altos", "Árboles (vegetación alta)"),
        opt("arbustos_flores", "Arbustos ornamentales con flores"),
        opt("arboles_frutales", "Árboles frutales"),
        opt("enredaderas", "Enredaderas / trepadoras"),
        opt("hortalizas", "Hortalizas"),
        opt("aromaticas", "Aromáticas"),
        opt("medicinales", "Medicinales"),
        opt("acuaticas", "Acuáticas"),
    ];

    let q16 = base_question(
        "comentarios_adicionales",
        "Comentarios adicionales",
        QuestionType::LongText,
        false,
    );

    let mut q17 = base_question(
        "archivos_enviados",
        "Archivos enviados (provisional)",
        QuestionType::File,
        false,
    );
    q17.help_text = Some(
        "Ítem provisional de referencia; la carga de fotografías/archivos se habilita en Fase 3."
            .to_string(),
    );

    FormSchema {
        sections: vec![
            FormSection {
                id: "sec_datos_generales".to_string(),
                title: "Datos generales".to_string(),
                description: None,
                questions: vec![q1, q2],
            },
            FormSection {
                id: "sec_grupo_capacidad".to_string(),
                title: "Composición familiar y capacidad instalada".to_string(),
                description: None,
                questions: vec![q3, q4, q5, q6, q7],
            },
            FormSection {
                id: "sec_horarios_uso".to_string(),
                title: "Preferencias de horarios y permanencias".to_string(),
                description: None,
                questions: vec![q8, q9, q10],
            },
            FormSection {
                id: "sec_equipamiento".to_string(),
                title: "Actividades y equipamientos".to_string(),
                description: None,
                questions: vec![q11],
            },
            FormSection {
                id: "sec_percepcion".to_string(),
                title: "Percepción ciudadana".to_string(),
                description: None,
                questions: vec![q12, q13, q14, q15],
            },
            FormSection {
                id: "sec_cierre".to_string(),
                title: "Comentarios y archivos".to_string(),
                description: None,
                questions: vec![q16, q17],
            },
        ],
    }
}

fn validate_form_title(title: &str) -> Result<String, AppError> {
    let trimmed = title.trim();
    if trimmed.chars().count() < 2 || trimmed.chars().count() > 160 {
        return Err(AppError::unprocessable(
            "invalid_form_title",
            "El título del formulario debe tener entre 2 y 160 caracteres.",
        ));
    }
    Ok(trimmed.to_string())
}

#[derive(FromRow)]
struct FormVersionMetaRow {
    id: Uuid,
    form_id: Uuid,
    version_number: i32,
    status: String,
    published_at: Option<DateTime<Utc>>,
    updated_at: DateTime<Utc>,
}

pub async fn list_forms(
    user: AuthUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
) -> Result<Json<FormsListResponse>, AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;

    let headers = sqlx::query_as::<_, FormHeaderRow>(
        r#"
        SELECT id, project_id, title, description, created_at, updated_at
        FROM forms
        WHERE project_id = $1
        ORDER BY created_at DESC
        LIMIT 100
        "#,
    )
    .bind(project_id)
    .fetch_all(&state.pool)
    .await?;

    let versions = sqlx::query_as::<_, FormVersionMetaRow>(
        r#"
        SELECT id, form_id, version_number, status, published_at, updated_at
        FROM form_versions
        WHERE project_id = $1
        ORDER BY version_number DESC
        "#,
    )
    .bind(project_id)
    .fetch_all(&state.pool)
    .await?;

    let forms = headers
        .into_iter()
        .map(|h| {
            let published_version = versions
                .iter()
                .find(|v| v.form_id == h.id && v.status == "published")
                .map(|v| FormVersionSummaryDto {
                    id: v.id,
                    version_number: v.version_number,
                    status: v.status.clone(),
                    published_at: v.published_at,
                    updated_at: v.updated_at,
                });
            let draft_version = if user.is_admin() {
                versions
                    .iter()
                    .find(|v| v.form_id == h.id && v.status == "draft")
                    .map(|v| FormVersionSummaryDto {
                        id: v.id,
                        version_number: v.version_number,
                        status: v.status.clone(),
                        published_at: v.published_at,
                        updated_at: v.updated_at,
                    })
            } else {
                None
            };

            FormListItemDto {
                id: h.id,
                project_id: h.project_id,
                title: h.title,
                description: h.description,
                published_version,
                draft_version,
                created_at: h.created_at,
                updated_at: h.updated_at,
            }
        })
        .collect();

    Ok(Json(FormsListResponse { forms }))
}

pub async fn create_form(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path(project_id): Path<Uuid>,
    Json(payload): Json<CreateFormRequest>,
) -> Result<(StatusCode, Json<FormDetailResponse>), AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;

    let use_template = payload.template.as_deref() == Some("villa_candida");
    let default_title = if use_template {
        "Encuesta territorial (referencia Villa Cándida)"
    } else {
        "Nuevo formulario"
    };
    let title = validate_form_title(payload.title.as_deref().unwrap_or(default_title))?;
    let description = payload.description.trim().to_string();
    if description.chars().count() > 2000 {
        return Err(AppError::unprocessable(
            "invalid_description",
            "La descripción no puede superar los 2000 caracteres.",
        ));
    }

    let schema = if use_template {
        villa_candida_template()
    } else {
        FormSchema::default()
    };
    let schema_json = serde_json::to_value(&schema).map_err(AppError::internal)?;

    let mut tx = state.pool.begin().await?;
    let form_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO forms (project_id, title, description, created_by)
        VALUES ($1, $2, $3, $4)
        RETURNING id
        "#,
    )
    .bind(project_id)
    .bind(&title)
    .bind(&description)
    .bind(admin.id)
    .fetch_one(&mut *tx)
    .await?;

    let version_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO form_versions (form_id, project_id, version_number, status, schema_json, ui_json)
        VALUES ($1, $2, 1, 'draft', $3, '{}'::jsonb)
        RETURNING id
        "#,
    )
    .bind(form_id)
    .bind(project_id)
    .bind(&schema_json)
    .fetch_one(&mut *tx)
    .await?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "form.created",
        "form",
        Some(form_id),
        json!({ "project_id": project_id, "template": payload.template, "version_id": version_id }),
    )
    .await?;

    tx.commit().await?;

    let detail = fetch_form_detail(&state.pool, project_id, form_id, true).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn get_form(
    user: AuthUser,
    State(state): State<AppState>,
    Path((project_id, form_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<FormDetailResponse>, AppError> {
    ensure_project_access(&state.pool, &user, project_id).await?;
    let detail = fetch_form_detail(&state.pool, project_id, form_id, user.is_admin()).await?;
    Ok(Json(detail))
}

pub async fn create_version(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path((project_id, form_id)): Path<(Uuid, Uuid)>,
    payload: Option<Json<CreateVersionRequest>>,
) -> Result<(StatusCode, Json<FormVersionDto>), AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;
    let source_version_id = payload.and_then(|Json(p)| p.source_version_id);

    let mut tx = state.pool.begin().await?;

    let form_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM forms WHERE id = $1 AND project_id = $2)")
            .bind(form_id)
            .bind(project_id)
            .fetch_one(&mut *tx)
            .await?;
    if !form_exists {
        return Err(AppError::not_found("Formulario no encontrado."));
    }

    let has_draft: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM form_versions WHERE form_id = $1 AND status = 'draft')",
    )
    .bind(form_id)
    .fetch_one(&mut *tx)
    .await?;
    if has_draft {
        return Err(AppError::conflict(
            "draft_already_exists",
            "Ya existe una versión en borrador abierta para este formulario.",
        ));
    }

    let (next_num, schema_json, ui_json): (i32, Value, Value) = match source_version_id {
        Some(src_id) => {
            let src: (Value, Value) = sqlx::query_as(
                "SELECT schema_json, ui_json FROM form_versions WHERE id = $1 AND form_id = $2 AND project_id = $3",
            )
            .bind(src_id)
            .bind(form_id)
            .bind(project_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::not_found("Versión origen no encontrada."))?;

            let max_num: i32 = sqlx::query_scalar(
                "SELECT COALESCE(MAX(version_number), 0) FROM form_versions WHERE form_id = $1",
            )
            .bind(form_id)
            .fetch_one(&mut *tx)
            .await?;

            (max_num + 1, src.0, src.1)
        }
        None => {
            let latest: (i32, Value, Value) = sqlx::query_as(
                "SELECT version_number, schema_json, ui_json FROM form_versions WHERE form_id = $1 ORDER BY version_number DESC LIMIT 1",
            )
            .bind(form_id)
            .fetch_one(&mut *tx)
            .await?;
            (latest.0 + 1, latest.1, latest.2)
        }
    };

    let created = sqlx::query_as::<_, FormVersionDto>(
        r#"
        INSERT INTO form_versions (form_id, project_id, version_number, status, schema_json, ui_json)
        VALUES ($1, $2, $3, 'draft', $4, $5)
        RETURNING id, form_id, project_id, version_number, status, schema_json, ui_json, published_at, created_at, updated_at
        "#,
    )
    .bind(form_id)
    .bind(project_id)
    .bind(next_num)
    .bind(&schema_json)
    .bind(&ui_json)
    .fetch_one(&mut *tx)
    .await?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "form.version_created",
        "form_version",
        Some(created.id),
        json!({ "form_id": form_id, "version_number": next_num }),
    )
    .await?;

    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub async fn update_version(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path((project_id, form_id, version_id)): Path<(Uuid, Uuid, Uuid)>,
    Json(payload): Json<UpdateFormVersionRequest>,
) -> Result<Json<FormVersionDto>, AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;

    let mut tx = state.pool.begin().await?;
    let current = sqlx::query_as::<_, FormVersionDto>(
        r#"
        SELECT id, form_id, project_id, version_number, status, schema_json, ui_json, published_at, created_at, updated_at
        FROM form_versions
        WHERE id = $1 AND form_id = $2 AND project_id = $3
        FOR UPDATE
        "#,
    )
    .bind(version_id)
    .bind(form_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("Versión de formulario no encontrada."))?;

    if current.status != "draft" {
        return Err(AppError::conflict(
            "immutable_form_version",
            "Las versiones publicadas son inmutables. Crea una nueva versión borrador para editar.",
        ));
    }

    if payload.title.is_some() || payload.description.is_some() {
        let form_row = sqlx::query_as::<_, FormHeaderRow>(
            "SELECT id, project_id, title, description, created_at, updated_at FROM forms WHERE id = $1 FOR UPDATE",
        )
        .bind(form_id)
        .fetch_one(&mut *tx)
        .await?;

        let new_title = match &payload.title {
            Some(t) => validate_form_title(t)?,
            None => form_row.title,
        };
        let new_desc = match &payload.description {
            Some(d) => d.trim().to_string(),
            None => form_row.description,
        };
        if new_desc.chars().count() > 2000 {
            return Err(AppError::unprocessable(
                "invalid_description",
                "La descripción no puede superar los 2000 caracteres.",
            ));
        }
        sqlx::query(
            "UPDATE forms SET title = $2, description = $3, updated_at = now() WHERE id = $1",
        )
        .bind(form_id)
        .bind(&new_title)
        .bind(&new_desc)
        .execute(&mut *tx)
        .await?;
    }

    let next_schema = match payload.schema_json {
        Some(raw) => {
            let parsed: FormSchema = serde_json::from_value(raw).map_err(|_| {
                AppError::unprocessable(
                    "invalid_schema",
                    "El esquema del formulario tiene formato inválido.",
                )
            })?;
            validate_form_schema(&parsed, false)?;
            serde_json::to_value(&parsed).map_err(AppError::internal)?
        }
        None => current.schema_json,
    };

    let next_ui = match payload.ui_json {
        Some(ui) if ui.is_object() => ui,
        Some(_) => {
            return Err(AppError::unprocessable(
                "invalid_ui_json",
                "ui_json debe ser un objeto JSON.",
            ));
        }
        None => current.ui_json,
    };

    let updated = sqlx::query_as::<_, FormVersionDto>(
        r#"
        UPDATE form_versions
        SET schema_json = $2, ui_json = $3, updated_at = now()
        WHERE id = $1
        RETURNING id, form_id, project_id, version_number, status, schema_json, ui_json, published_at, created_at, updated_at
        "#,
    )
    .bind(version_id)
    .bind(&next_schema)
    .bind(&next_ui)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Json(updated))
}

pub async fn publish_version(
    AdminUser(admin): AdminUser,
    State(state): State<AppState>,
    Path((project_id, form_id, version_id)): Path<(Uuid, Uuid, Uuid)>,
) -> Result<Json<FormVersionDto>, AppError> {
    ensure_project_access(&state.pool, &admin, project_id).await?;

    let mut tx = state.pool.begin().await?;
    let current = sqlx::query_as::<_, FormVersionDto>(
        r#"
        SELECT id, form_id, project_id, version_number, status, schema_json, ui_json, published_at, created_at, updated_at
        FROM form_versions
        WHERE id = $1 AND form_id = $2 AND project_id = $3
        FOR UPDATE
        "#,
    )
    .bind(version_id)
    .bind(form_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("Versión de formulario no encontrada."))?;

    if current.status == "published" {
        return Err(AppError::conflict(
            "already_published",
            "Esta versión ya está publicada.",
        ));
    }

    let parsed: FormSchema = serde_json::from_value(current.schema_json.clone()).map_err(|_| {
        AppError::unprocessable(
            "invalid_schema",
            "El esquema guardado no es válido para publicar.",
        )
    })?;
    validate_form_schema(&parsed, true)?;

    let published = sqlx::query_as::<_, FormVersionDto>(
        r#"
        UPDATE form_versions
        SET status = 'published', published_at = now(), published_by = $2, updated_at = now()
        WHERE id = $1
        RETURNING id, form_id, project_id, version_number, status, schema_json, ui_json, published_at, created_at, updated_at
        "#,
    )
    .bind(version_id)
    .bind(admin.id)
    .fetch_one(&mut *tx)
    .await?;

    record_audit(
        &mut *tx,
        Some(admin.id),
        "form.version_published",
        "form_version",
        Some(version_id),
        json!({ "form_id": form_id, "version_number": published.version_number }),
    )
    .await?;

    tx.commit().await?;
    Ok(Json(published))
}

async fn fetch_form_detail(
    pool: &sqlx::PgPool,
    project_id: Uuid,
    form_id: Uuid,
    include_drafts: bool,
) -> Result<FormDetailResponse, AppError> {
    let form = sqlx::query_as::<_, FormHeaderRow>(
        "SELECT id, project_id, title, description, created_at, updated_at FROM forms WHERE id = $1 AND project_id = $2",
    )
    .bind(form_id)
    .bind(project_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::not_found("Formulario no encontrado."))?;

    let versions = sqlx::query_as::<_, FormVersionDto>(
        r#"
        SELECT id, form_id, project_id, version_number, status, schema_json, ui_json, published_at, created_at, updated_at
        FROM form_versions
        WHERE form_id = $1 AND project_id = $2 AND ($3 OR status = 'published')
        ORDER BY version_number DESC
        "#,
    )
    .bind(form_id)
    .bind(project_id)
    .bind(include_drafts)
    .fetch_all(pool)
    .await?;

    Ok(FormDetailResponse { form, versions })
}
