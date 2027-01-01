export interface Person { work?:{planned:number;returned:number;review:number;attention:number;running:number}|null; gender?:string|null; birth_month?:string|null; age?:number|null; lifecycle_state: string; person_id: string; display_name: string; bio: string; current_branch: string; avatar?:string; completion?: { avatar?:string; done: number; total: number; next: string; capabilities?: { loaded: number; external_loaded: number } } }
export interface Model { id: string; provider: string; model: string }
export interface Session { conversation_id: string; person_id: string; model_profile: string; title: string; updated_at: string }
export interface Home { workspace: string; people: Person[]; models: Model[]; sessions: Session[] }
export interface Detail {
  history: {revision_id:string;status:string;published_at:string|null}[]; snapshot_matches:boolean
  person: Person; base: string | null; persona: string | null; model: string | null
  commits: { commit_id: string; message: string; committed_at: string }[]
  assets: { id: string; kind: string; name: string | null; date: string }[]
  studio: { confirmed: number; total: number }
}
export interface Candidate {
  candidate: string | null; hash: string | null; confirmed: boolean; valid: boolean; imported?: boolean
  sources?: Record<string, string>; recipe?: { provider: string; model: string; prompt: string; voice_id?: string | null }
}
export interface Capability {
  id: string; version: string; root: string; enabled: boolean; operations: string[]; entry: string | null
  permissions: string[]; granted: string[]; issues: string[]
  name: string | null; summary: string; description: string; homepage: string | null; readme: string | null
  operation_docs: Record<string, string>; permission_docs: Record<string, string>; loaded_by: string[]
}
export interface BuiltinCapability { id: string; title: string; description: string; details: string; core: boolean }
export interface MarketItem {
  id: string; name: string; summary: string; description: string; provider: string; source_hint: string
  installed: boolean; enabled: boolean; ready: boolean; operations: string[]; registered: string[]; issues: string[]; loaded_by: string[]
}
export interface ScaffoldSpec {
  id: string; name: string; summary: string; description: string; language: 'python' | 'node'
  operations: Record<string, string>; permissions: string[]
}
export interface TrialResult {
  trial: string; sample_input: { path: string; sha256: string }; response: { ok: boolean; artifacts: { kind: string; path: string; sha256: string }[]; error: { code: string; message: string } | null } | null
  error: { code: string; message: string } | null
}
export const stateLabel = (s: string) => ({ Returned:'已退回',Planned:'待确认', Running: '进行中', Paused: '已暂停', NeedsHuman: '待人工处理', ReviewRequired: '待审核', Completed: '已完成', Failed: '失败', Cancelled: '已取消' } as Record<string,string>)[s] || s
export interface Operation {
  capability: string; operation: string; title: string; description: string; input_kinds: string[]; platforms: string[]
  external: string; review: boolean; installed: boolean; ready: boolean
}
export interface PersonCapability {
  id: string; version: string; operations: string[]; permissions: string[]; granted: string[]; enabled: boolean; issues: string[]
  loaded: boolean; ready: boolean; title: string | null; description: string | null; core: boolean; external: boolean; details: string
}
export interface Account { platform: string; id: string; appid: string; note: string; updated_at: string }
export interface Artifact { step: string; index: number; kind: string; path: string; sha256: string }
export interface TaskDetail {
  display_state:string;verified:boolean|null
  conversation?:string|null
  speech?:{resume?:boolean;brand?:string;assets?:Record<string,string>;characters?:number;error?:string;provider:string;voice_id:string;model:string;digest:string;lines:string[]}|null
  task: { task_id: string; title: string; goal: string; state: string; stop_reason: string | null
    steps: { step_id: string; ordinal: number; kind: string; status: string; output_refs: unknown; verify_result: unknown }[] }
  review: { artifact_kind:string; revision: number; sha256: string; body: string; status: string; note: string | null } | null
  actions: string[]
  artifacts: Artifact[]
}
export interface Studio {
  steps: Record<string, Candidate>
  history: Record<string, { candidate: string; recipe?: { provider: string; model: string; prompt: string } }[]>
  confirmed: number; total: number; saved: unknown
  providers: { id: string; provider: string; models: Record<string, string>; references?: Record<string, string[]>; external?: boolean; issues?: string[] }[]
}
export interface Message { seq?:number; tools?:string[]; role: 'user' | 'assistant'; content: string }

export async function request(path: string, body?: object): Promise<Response> {
  const binary = body instanceof File || body instanceof FormData
  if (body instanceof File && body.size > 32 * 1024 * 1024) throw Error('文件不能超过 32 MiB。')
  const res = await fetch('/api/' + path, {
    headers: { 'X-AIF': '1', ...(body instanceof FormData ? {} : { 'Content-Type': binary ? 'application/octet-stream' : 'application/json' }) },
    method: body ? 'POST' : 'GET', body: binary ? (body as File | FormData) : JSON.stringify(body),
  })
  if (!res.ok) {
    const data = await res.json().catch(() => null)
    throw Error(data?.error || `请求失败（${res.status}），请检查输入。`)
  }
  return res
}

export async function api<T>(path: string, body?: object): Promise<T> {
  return (await request(path, body)).json()
}

// POST SSE: Axum emits a single JSON data line per event. A chunk may split a UTF-8 character.
export async function stream(path: string, input: object, update: (id: string, text: string) => void) {
  const res = await request(path, input)
  const reader = res.body!.pipeThrough(new TextDecoderStream()).getReader()
  let buffer = '', reply = '', id = ''
  try {
    for (;;) {
      const chunk = await reader.read()
      if (chunk.done) throw Error('连接中断，请刷新核对会话记录。')
      buffer += chunk.value
      const lines = buffer.split('\n')
      buffer = lines.pop()!
      for (const line of lines) {
        if (!line.startsWith('data:')) continue
        const event = JSON.parse(line.slice(5))
        if (event.error) throw Error(event.error)
        if (event.conversation) id = event.conversation
        reply = event.reply ?? (reply + (event.delta || ''))
        update(id, reply)
        if ('reply' in event) return
      }
    }
  } finally { reader.releaseLock() }
}

export const date = (iso: string) => new Date(iso).toLocaleString('zh-CN', {
  month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false,
})
export function explain(e: unknown) { return e instanceof Error ? e.message : '操作失败，请刷新核对。' }

const portraits = Object.values(import.meta.glob('../art/[1-6].svg', { eager: true, query: '?url', import: 'default' })) as string[]
export function portrait(name: string) {
  const code = Array.from(name).reduce((hash, ch) => hash * 31 + ch.codePointAt(0)! | 0, 0)
  return portraits[Math.abs(code) % portraits.length]
}
