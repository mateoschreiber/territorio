import type { FormQuestion, FormSchema } from './types';

export function isQuestionVisible(
	question: FormQuestion,
	answers: Record<string, unknown>
): boolean {
	const cond = question.condition;
	if (!cond) return true;
	const target = answers[cond.question_id];
	if (target === undefined || target === null) {
		return cond.operator === 'ne';
	}
	switch (cond.operator) {
		case 'eq':
			return target === cond.value;
		case 'ne':
			return target !== cond.value;
		case 'includes':
			return Array.isArray(target) && target.includes(cond.value);
	}
}

export function isQuestionAnswered(
	question: FormQuestion,
	answers: Record<string, unknown>
): boolean {
	const val = answers[question.id];
	switch (question.question_type) {
		case 'short_text':
		case 'long_text':
			return typeof val === 'string' && val.trim().length > 0;
		case 'single_choice':
		case 'select': {
			if (typeof val !== 'string' || val.length === 0) return false;
			if (val === '__other__') {
				const other = answers[`${question.id}__other`];
				return typeof other === 'string' && other.trim().length > 0;
			}
			return true;
		}
		case 'multi_choice': {
			if (!Array.isArray(val) || val.length === 0) return false;
			if (val.includes('__other__')) {
				const other = answers[`${question.id}__other`];
				return typeof other === 'string' && other.trim().length > 0;
			}
			return true;
		}
		case 'boolean':
			return typeof val === 'boolean';
		case 'number':
		case 'scale':
			return typeof val === 'number' && Number.isFinite(val);
		case 'file':
			return Array.isArray(val) && val.length > 0;
	}
}

export interface MissingField {
	sectionIndex: number;
	sectionTitle: string;
	questionId: string;
	label: string;
}

export function findMissingRequired(
	schema: FormSchema,
	answers: Record<string, unknown>
): MissingField[] {
	const missing: MissingField[] = [];
	schema.sections.forEach((sec, idx) => {
		for (const q of sec.questions) {
			if (!q.required || !isQuestionVisible(q, answers)) continue;
			if (!isQuestionAnswered(q, answers)) {
				missing.push({
					sectionIndex: idx,
					sectionTitle: sec.title,
					questionId: q.id,
					label: q.label
				});
			}
		}
	});
	return missing;
}
