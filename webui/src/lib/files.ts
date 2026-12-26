/** File helpers shared by the document views. */

export function formatBytes(bytes: number): string {
	if (bytes < 1024) return `${bytes} B`;
	if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
	if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
	return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export type FileKind = 'image' | 'pdf' | 'markdown' | 'text' | 'other';

export function fileKind(mimeType: string): FileKind {
	if (mimeType.startsWith('image/')) return 'image';
	if (mimeType === 'application/pdf') return 'pdf';
	if (mimeType === 'text/markdown') return 'markdown';
	if (mimeType.startsWith('text/')) return 'text';
	return 'other';
}
