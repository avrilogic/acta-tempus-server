/**
 * Documents and screenshots without their content: that goes over plain HTTP,
 * see lib/uploads.ts and `/api/documents/<id>`, `/api/screenshots/<id>`.
 */
import { documents, screenshots } from '#lib/api.js';
import type {
	Document as PbDocument,
	PageDocument as PbPageDocument
} from '#lib/gen/acta/files/v1/files_pb.js';
import type { Document } from '#lib/types.js';
import type { DocumentTarget } from '#lib/uploads.js';
import { instant, ms, msOrNull } from './wire.js';

/** What the text of a note may have at most, in bytes: a call takes 2 MiB in all. */
export const MAX_NOTE_BYTES = 2 * 1024 * 1024 - 1024;

function toDocument(d: PbDocument | PbPageDocument): Document {
	return {
		id: d.id,
		projectId: d.projectId ?? null,
		entryId: d.entryId ?? null,
		orgId: d.orgId,
		userId: d.userId,
		filename: d.filename,
		mimeType: d.mimeType,
		size: d.size,
		createdAt: ms(d.createdAt)
	};
}

/** The documents of an entry, or those of a project that belong to no entry; the newest first. */
export async function listDocuments(target: DocumentTarget): Promise<Document[]> {
	return (await documents.list(target)).documents.map(toDocument);
}

/** A document with its surroundings, as `/documents` lists it. */
export interface DocumentRow extends Document {
	projectTitle: string | null;
	customerId: string | null;
	entryDescription: string | null;
	entryStartedAt: number | null;
	/** Full name. */
	uploader: string | null;
	/** Uploaded by oneself or at an own entry. */
	mine: boolean;
}

/** An own recent entry as a place for an upload. */
export interface UploadEntry {
	id: string;
	projectId: string;
	startedAt: number;
	description: string;
}

/** Every document one may see (docu/feat/collaboration D4) and the own entries of the last 60 days. */
export async function loadDocuments(): Promise<{
	documents: DocumentRow[];
	uploadEntries: UploadEntry[];
}> {
	const res = await documents.page({});
	return {
		documents: res.documents.map((d) => ({
			...toDocument(d),
			projectTitle: d.projectTitle ?? null,
			customerId: d.customerId ?? null,
			entryDescription: d.entryDescription ?? null,
			entryStartedAt: msOrNull(d.entryStartedAt),
			uploader: d.uploader ?? null,
			mine: d.mine
		})),
		uploadEntries: res.uploadEntries.map((e) => ({
			id: e.id,
			projectId: e.projectId,
			startedAt: ms(e.startedAt),
			description: e.description
		}))
	};
}

/** Replaces the text of a note, at most `MAX_NOTE_BYTES`. */
export async function saveNote(id: string, content: string): Promise<void> {
	await documents.updateContent({ id, content });
}

export async function renameDocument(id: string, filename: string): Promise<void> {
	await documents.rename({ id, filename });
}

export async function deleteDocument(id: string): Promise<void> {
	await documents.delete({ id });
}

export interface Screenshot {
	id: string;
	projectId: string | null;
	capturedAt: number;
}

/** The own latest 200, the newest first. */
export async function listScreenshots(): Promise<Screenshot[]> {
	return (await screenshots.list({})).screenshots.map((s) => ({
		id: s.id,
		projectId: s.projectId ?? null,
		capturedAt: ms(s.capturedAt)
	}));
}

export async function deleteScreenshot(id: string): Promise<void> {
	await screenshots.delete({ id });
}

/** Deletes the own screenshots of a time, both ends included; without a range all of them. */
export async function deleteScreenshots(
	range: { from?: number; before?: number } = {}
): Promise<void> {
	await screenshots.deleteRange({
		from: range.from === undefined ? undefined : instant(range.from),
		before: range.before === undefined ? undefined : instant(range.before)
	});
}
