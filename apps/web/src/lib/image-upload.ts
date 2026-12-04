const MAX_CLIENT_DIM = 2048;

function jpegFileName(original: string): string {
	const dot = original.lastIndexOf('.');
	const base = dot > 0 ? original.slice(0, dot) : original;
	return `${base || 'foto'}.jpg`;
}

/**
 * Redimensiona y convierte imágenes en el cliente (hasta 2048 px JPEG) para evitar
 * cargas móviles pesadas (>2 MB) y normalizar fotos de cámara o galería.
 * Si el navegador no puede decodificar el archivo, devuelve el original intacto.
 */
export async function prepareImageForUpload(file: File): Promise<File> {
	if (typeof document === 'undefined' || typeof createImageBitmap === 'undefined') {
		return file;
	}
	try {
		const bitmap = await createImageBitmap(file);
		try {
			const { width, height } = bitmap;
			if (width <= 0 || height <= 0) return file;
			const scale = Math.min(1, MAX_CLIENT_DIM / Math.max(width, height));
			const targetW = Math.max(1, Math.round(width * scale));
			const targetH = Math.max(1, Math.round(height * scale));

			const canvas = document.createElement('canvas');
			canvas.width = targetW;
			canvas.height = targetH;
			const ctx = canvas.getContext('2d');
			if (!ctx) return file;

			ctx.drawImage(bitmap, 0, 0, targetW, targetH);
			const blob = await new Promise<Blob | null>((resolve) =>
				canvas.toBlob((b) => resolve(b), 'image/jpeg', 0.85)
			);
			if (!blob || blob.size === 0) return file;
			if (blob.size > file.size && file.type === 'image/jpeg' && scale === 1) {
				return file;
			}
			return new File([blob], jpegFileName(file.name), {
				type: 'image/jpeg',
				lastModified: file.lastModified
			});
		} finally {
			bitmap.close();
		}
	} catch {
		return file;
	}
}
