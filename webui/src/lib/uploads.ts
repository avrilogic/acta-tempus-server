import type { Document } from '#lib/types.js';

/** A file chosen in the UI and not stored yet. */
export type PendingFile = {
	key: string;
	file: File;
	/** 0–1 while uploading; null while waiting (e.g. until the entry is saved). */
	progress: number | null;
	error?: string;
};

/** Where a document goes: an entry, or a project (docu/feat/collaboration D1, D2). */
export type DocumentTarget = { entryId: string } | { projectId: string };

/**
 * Uploads one file with progress. Resolves with the stored document; rejects
 * with the server's message (e.g. uploads disabled, quota reached).
 */
export function uploadFile(
	file: File,
	target: DocumentTarget,
	onProgress?: (fraction: number) => void
): Promise<Document> {
	const body = new FormData();
	for (const [key, value] of Object.entries(target)) body.append(key, value);
	body.append('file', file);
	return new Promise((resolve, reject) => {
		const xhr = new XMLHttpRequest();
		xhr.open('POST', '/api/documents');
		xhr.upload.onprogress = (e) => {
			if (e.lengthComputable) onProgress?.(e.loaded / e.total);
		};
		xhr.onload = () => {
			if (xhr.status >= 200 && xhr.status < 300) {
				resolve(JSON.parse(xhr.responseText).document as Document);
			} else {
				reject(new Error(serverMessage(xhr.responseText) || `HTTP ${xhr.status}`));
			}
		};
		xhr.onerror = () => reject(new Error('Netzwerkfehler'));
		xhr.send(body);
	});
}

export async function createNote(
	target: DocumentTarget,
	filename: string,
	content: string
): Promise<Document> {
	const body = new FormData();
	for (const [key, value] of Object.entries(target)) body.append(key, value);
	body.append('filename', filename);
	body.append('textContent', content);
	const res = await fetch('/api/documents', { method: 'POST', body });
	const text = await res.text();
	if (!res.ok) throw new Error(serverMessage(text) || `HTTP ${res.status}`);
	return JSON.parse(text).document as Document;
}

/** A refusal is JSON `{ message }`; what stands in between may answer with plain text. */
function serverMessage(text: string): string {
	try {
		return (JSON.parse(text) as { message?: string }).message ?? text;
	} catch {
		return text;
	}
}
