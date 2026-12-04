import Dexie, { type Table } from 'dexie';
import type { FormSchema, SubmissionParticipationMode, VoluntaryData } from './types';

export type DraftSyncState = 'local' | 'pending' | 'synced' | 'error' | 'conflict';

export interface LocalSubmissionDraft {
	id: string;
	userId: string;
	projectId: string;
	code?: string;
	label?: string;
	formId: string;
	formTitle: string;
	formVersionId: string;
	versionNumber: number;
	schema: FormSchema;
	participationMode: SubmissionParticipationMode;
	voluntaryData: VoluntaryData;
	answers: Record<string, unknown>;
	serverRevision: number | null;
	syncState: DraftSyncState;
	lastError: string | null;
	conflictRevision: number | null;
	updatedAt: string;
}

class TerritorioDraftsDB extends Dexie {
	submissionDrafts!: Table<LocalSubmissionDraft, string>;

	constructor() {
		super('territorio_drafts_v1');
		this.version(1).stores({
			submissionDrafts: 'id, [userId+projectId], syncState, updatedAt'
		});
	}
}

const db = typeof indexedDB !== 'undefined' ? new TerritorioDraftsDB() : null;

export async function saveLocalDraft(draft: LocalSubmissionDraft): Promise<void> {
	if (!db) return;
	await db.submissionDrafts.put({
		...draft,
		updatedAt: new Date().toISOString()
	});
}

export async function getLocalDraft(id: string, userId: string): Promise<LocalSubmissionDraft | null> {
	if (!db) return null;
	const item = await db.submissionDrafts.get(id);
	if (!item || item.userId !== userId) return null;
	return item;
}

export async function listLocalDrafts(
	userId: string,
	projectId: string
): Promise<LocalSubmissionDraft[]> {
	if (!db) return [];
	const rows = await db.submissionDrafts
		.where('[userId+projectId]')
		.equals([userId, projectId])
		.toArray();
	return rows.sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
}

export async function deleteLocalDraft(id: string): Promise<void> {
	if (!db) return;
	await db.submissionDrafts.delete(id);
}

export async function clearProjectLocalDrafts(userId: string, projectId: string): Promise<void> {
	if (!db) return;
	await db.submissionDrafts.where('[userId+projectId]').equals([userId, projectId]).delete();
}

export async function markDraftSynced(
	id: string,
	serverRevision: number,
	clearVoluntaryAfterAck = true
): Promise<void> {
	if (!db) return;
	const current = await db.submissionDrafts.get(id);
	if (!current) return;
	await db.submissionDrafts.put({
		...current,
		serverRevision,
		syncState: 'synced',
		lastError: null,
		conflictRevision: null,
		voluntaryData: clearVoluntaryAfterAck ? {} : current.voluntaryData,
		updatedAt: new Date().toISOString()
	});
}

export function syncStateLabel(state: DraftSyncState): string {
	switch (state) {
		case 'local':
			return 'Solo local';
		case 'pending':
			return 'Pendiente de envío';
		case 'synced':
			return 'Confirmado en servidor';
		case 'error':
			return 'Error al sincronizar';
		case 'conflict':
			return 'Conflicto de cambios';
	}
}
