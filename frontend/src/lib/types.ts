export type Method = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE' | 'HEAD' | 'OPTIONS';

export const METHODS: Method[] = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'];

export type AuthType = 'none' | 'inherit' | 'bearer' | 'basic' | 'api_key';
export type ApiKeyLocation = 'header' | 'query';
export type BodyType = 'none' | 'json' | 'raw' | 'graphql' | 'form_urlencoded' | 'multipart';

export interface Auth {
	type: AuthType;
	token?: string;
	username?: string;
	password?: string;
	name?: string;
	value?: string;
	location?: ApiKeyLocation;
}

export interface Body {
	type: BodyType;
	content?: string;
	query?: string;
	variables?: string;
	fields?: Record<string, string>;
	/** Multipart: urutan dipertahankan dan nama boleh berulang. */
	multipart?: MultipartField[];
}

export interface MultipartField {
	name: string;
	value?: string;
	/** Diisi untuk unggahan; `data` adalah base64. */
	file?: { file_name: string; content_type: string; data: string };
}

export interface ReqDef {
	id: string;
	name: string;
	method: Method;
	url: string;
	headers: [string, string][];
	auth: Auth;
	body: Body;
	/** Fase 5. Optional so old collections and imports keep working. */
	pre_request_script?: string;
	tests?: string;
	/** Nama header koleksi yang tidak dikirim untuk request ini. */
	disabled_headers?: string[];
}

export interface Folder {
	id: string;
	name: string;
	folders: Folder[];
	requests: ReqDef[];
	/** Header yang diwariskan ke semua request di folder ini dan turunannya. */
	headers: [string, string][];
	auth: Auth;
	headers_enabled: boolean;
	auth_enabled: boolean;
}

export interface Collection {
	schema_version: number;
	name: string;
	requests: ReqDef[];
	folders: Folder[];
	/** Header yang diwarisi semua request; request menang per nama. */
	headers: [string, string][];
	/** Auth default koleksi; request dengan auth `inherit` memakai ini. */
	auth: Auth;
	/** Matikan seluruh header warisan tanpa menghapus isinya. */
	headers_enabled: boolean;
	/** Matikan seluruh auth warisan tanpa menghapus isinya. */
	auth_enabled: boolean;
}

export interface Var {
	value: string;
	secret?: boolean;
}

export interface Environment {
	id?: number;
	name: string;
	vars: Record<string, Var>;
}

export interface Workspace {
	id: number;
	name: string;
	personal: boolean;
	role: 'owner' | 'editor' | 'viewer';
}

export interface CollectionSummary {
	id: number;
	name: string;
	version: number;
	updated_at: number;
}

export interface HistoryEntry {
	id: number;
	method: string;
	url: string;
	status: number | null;
	duration_ms: number | null;
	size_bytes: number | null;
	request_name: string;
	created_at: number;
}

export interface Meta {
	status: number;
	size: number | null;
	size_limit: number;
	timings: { resolve_ms: number; ttfb_ms: number };
	missing_vars: string[];
}

export interface Result {
	status: number;
	statusText: string;
	headers: [string, string][];
	body: string;
	meta: Meta | null;
	total_ms: number;
	body_bytes: number;
	error?: string;
	/** Set by a pre-request script through `/api/proxy/send` (Fase 5). Secret names appear in
	 * `masked` only: header values are ISO-8859-1, so no mask glyph can travel there. */
	script?: {
		set?: Record<string, string>;
		masked?: string[];
		unset?: string[];
		logs?: ScriptLog[];
	} | null;
}

// ---------- Fase 5: scripting & runner ----------

export interface TestCase {
	name: string;
	passed: boolean;
	error?: string;
}

export interface ScriptLog {
	level: string;
	message: string;
}

export interface ScriptRun {
	tests: TestCase[];
	logs: ScriptLog[];
	set: Record<string, string>;
	unset: string[];
	error: string | null;
}

export interface RequestOutcome {
	name: string;
	path: string[];
	method: string;
	url: string;
	status: number | null;
	ms: number;
	size: number;
	tests: TestCase[];
	logs: ScriptLog[];
	set_vars: string[];
	error?: string | null;
}

export interface RowReport {
	row: number;
	data: Record<string, string>;
	requests: RequestOutcome[];
}

export interface RunReport {
	collection: string;
	started_at: number;
	duration_ms: number;
	total: number;
	passed: number;
	failed: number;
	rows: RowReport[];
}

export interface RunDone {
	status: 'done';
	ok: boolean;
	report: RunReport;
	failures: string[];
}

export interface VersionEntry {
	id: number;
	version: number;
	created_at: number;
	size: number;
	author: string | null;
}
