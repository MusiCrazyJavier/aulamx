// SPDX-License-Identifier: GPL-3.0-or-later
export class ApiError extends Error {
  status: number;
  code: string;
  constructor(status: number, code: string, message: string) {
    super(message);
    this.status = status;
    this.code = code;
  }
}

type Listener = (detail: { status: number; code: string }) => void;
const listeners = new Set<Listener>();
export function onApiEvent(fn: Listener): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}
function emit(detail: { status: number; code: string }) {
  listeners.forEach((l) => l(detail));
}

async function parseError(res: Response): Promise<ApiError> {
  let code = 'error';
  let message = `Error ${res.status}`;
  try {
    const data = await res.json();
    if (data?.error) message = data.error;
    if (data?.code) code = data.code;
  } catch {
    // respuesta no JSON
  }
  return new ApiError(res.status, code, message);
}

export async function api<T>(path: string, options: { method?: string; body?: unknown; silent401?: boolean } = {}): Promise<T> {
  const method = options.method ?? (options.body !== undefined ? 'POST' : 'GET');
  const headers: Record<string, string> = { 'X-Requested-With': 'AulaMX' };
  let body: BodyInit | undefined;
  if (options.body !== undefined) {
    headers['Content-Type'] = 'application/json';
    body = JSON.stringify(options.body);
  }
  let res: Response;
  try {
    res = await fetch(path, { method, headers, body, credentials: 'same-origin', cache: 'no-store' });
  } catch {
    throw new ApiError(0, 'network', 'No se pudo conectar con el servidor local de AulaMX. Verifica que la aplicación esté abierta.');
  }
  if (!res.ok) {
    const err = await parseError(res);
    if (res.status === 401 && !options.silent401) emit({ status: 401, code: err.code });
    if (res.status === 423) emit({ status: 423, code: err.code });
    throw err;
  }
  if (res.status === 204) return undefined as T;
  return (await res.json()) as T;
}

function filenameFromDisposition(header: string | null, fallback: string): string {
  if (!header) return fallback;
  const star = /filename\*=UTF-8''([^;]+)/i.exec(header);
  if (star) {
    try {
      return decodeURIComponent(star[1]);
    } catch {
      // sigue
    }
  }
  const plain = /filename="?([^";]+)"?/i.exec(header);
  return plain ? plain[1] : fallback;
}

export async function apiDownload(path: string, body: unknown, fallbackName: string): Promise<string> {
  const res = await fetch(path, {
    method: 'POST',
    headers: { 'X-Requested-With': 'AulaMX', 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
    credentials: 'same-origin',
    cache: 'no-store',
  });
  if (!res.ok) {
    const err = await parseError(res);
    if (res.status === 401) emit({ status: 401, code: err.code });
    if (res.status === 423) emit({ status: 423, code: err.code });
    throw err;
  }
  const blob = await res.blob();
  const filename = filenameFromDisposition(res.headers.get('Content-Disposition'), fallbackName);
  saveBlob(blob, filename);
  return filename;
}

export function saveBlob(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  a.rel = 'noopener';
  a.style.display = 'none';
  document.body.appendChild(a);
  a.click();
  window.setTimeout(() => {
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  }, 4000);
}

export async function apiUploadBackup(path: string, file: File): Promise<any> {
  const buf = await file.arrayBuffer();
  const res = await fetch(path, {
    method: 'POST',
    headers: {
      'X-Requested-With': 'AulaMX',
      'Content-Type': 'application/octet-stream',
      'X-Filename': encodeURIComponent(file.name).replace(/%20/g, ' '),
    },
    body: buf,
    credentials: 'same-origin',
    cache: 'no-store',
  });
  if (!res.ok) {
    const err = await parseError(res);
    if (res.status === 401) emit({ status: 401, code: err.code });
    if (res.status === 423) emit({ status: 423, code: err.code });
    throw err;
  }
  return res.json();
}

export async function apiUploadRaw(path: string, body: BodyInit, headers: Record<string, string>): Promise<any> {
  const res = await fetch(path, {
    method: 'POST',
    headers: { 'X-Requested-With': 'AulaMX', ...headers },
    body,
    credentials: 'same-origin',
    cache: 'no-store',
  });
  if (!res.ok) {
    const err = await parseError(res);
    if (res.status === 401) emit({ status: 401, code: err.code });
    if (res.status === 423) emit({ status: 423, code: err.code });
    throw err;
  }
  return res.json();
}

export async function downloadExportedDatabase() {
  const res = await fetch('/api/export/database', {
    method: 'POST',
    headers: { 'X-Requested-With': 'AulaMX' },
    credentials: 'same-origin',
  });
  if (!res.ok) {
    const err = await parseError(res);
    if (res.status === 401) emit({ status: 401, code: err.code });
    if (res.status === 423) emit({ status: 423, code: err.code });
    throw err;
  }
  const blob = await res.blob();
  const filename = filenameFromDisposition(res.headers.get('Content-Disposition'), 'aulamx-base-abierta.sqlite');
  saveBlob(blob, filename);
  return filename;
}
