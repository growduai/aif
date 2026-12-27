<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { AlertTriangle, PackageOpen, Puzzle, RefreshCw, Trash2 } from 'lucide-vue-next'
import { api, explain, request, type Capability } from './api'

const emit = defineEmits<{ back: [] }>()
async function install(e: Event) {
  const file = (e.target as HTMLInputElement).files?.[0]
  if (!file) return
  await run(async () => {
    const form = new FormData()
    form.append('package', file)
    rows.value = await (await request('capabilities/install', form)).json()
    notice.value = `已安装 ${file.name}，默认禁用。请核对来源、入口和权限后再授权、启用。`
  })
  if (pick.value) pick.value.value = ''
}
const rows = ref<Capability[]>(), busy = ref(false), error = ref(''), notice = ref(''), pick = ref<HTMLInputElement>()
async function load() { rows.value = await api<Capability[]>('capabilities') }
async function run(fn: () => Promise<void>) {
  if (busy.value) return
  error.value = ''; notice.value = ''; busy.value = true
  try { await fn() } catch(e) { error.value = explain(e); await load().catch(() => {}) } finally { busy.value = false }
}
const act = (path: string, body: object, done: string) => run(async () => { rows.value = await (await request(`capabilities/${path}`, body)).json(); notice.value = done })
onMounted(() => run(load))
function source(c: Capability) { return c.root.replace(/[\\/]/g, '/').split('/').slice(-2).join('/') }
function remove(c: Capability) {
  if (confirm(`卸载 ${c.id}？授权记录会一并清除，能力目录本身不会被删除。`)) act(`${c.id}/uninstall`, {}, `已卸载 ${c.id}。`)
}
function toggle(c: Capability, p: string) {
  if (c.issues.length) return
  if (c.granted.includes(p)) act(`${c.id}/revoke`, { permission: p }, `已撤销 ${c.id} 的 ${p}。`)
  else if (confirm(`授权 ${c.id} 使用 ${p}？能力进程将获得对应权限，可能读取或写入工作区文件。`)) act(`${c.id}/grant`, { permission: p }, `已授权 ${c.id} 使用 ${p}。`)
}
</script>

<template>
  <section class="caps">
    <div class="row heading"><h1><Puzzle/> 能力管理</h1><span class="spacer"></span>
      <input hidden ref="pick" type="file" accept=".zip" @change="install">
      <button :disabled="busy" @click="pick?.click()"><PackageOpen/> 从 ZIP 安装</button>
      <button :disabled="busy" @click="run(load)"><RefreshCw/> 刷新</button></div>
    <p>能力是独立安装目录中的可执行程序，按协议 v1 接收一次 JSON 请求并交回产物。启用只允许新调用，授权按清单逐项发放。</p>
    <p role="alert" v-if="error">{{ error }}</p><p role="status" v-if="notice">{{ notice }}</p>
    <p v-if="!rows && !error">正在读取已安装能力…</p>
    <div v-if="rows && !rows.length" class="pane empty-caps">
      <h2>尚未安装能力</h2>
      <p>把能力目录（含 capability.toml）打成 ZIP，用右上角「从 ZIP 安装」上传；它会解到工作区 <code>extensions/&lt;id&gt;</code>，默认禁用。也可以在终端执行：</p>
      <pre>aip capability install &lt;能力目录&gt;
aip capability list</pre>
    </div>
    <article v-for="c in rows" :key="c.id" class="cap" :class="{ off: c.issues.length }">
      <div class="row"><h2>{{ c.id }}</h2><code>{{ c.version }}</code><span class="spacer"></span>
        <label class="switch"><input type="checkbox" :checked="c.enabled" :disabled="busy || !!c.issues.length" @change="act(`${c.id}/enabled`, { enabled: !c.enabled }, c.enabled ? `已禁用 ${c.id}。` : `已启用 ${c.id}。`)"> {{ c.enabled ? '已启用' : '已禁用' }}</label>
        <button :disabled="busy" @click="remove(c)"><Trash2/> 卸载</button></div>
      <p v-for="i in c.issues" :key="i" class="issue"><AlertTriangle/> {{ i }}</p>
      <dl>
        <dt>来源</dt><dd><code :title="c.root">{{ source(c) }}</code></dd>
        <template v-if="c.entry"><dt>入口</dt><dd><code>{{ c.entry }}</code></dd></template>
        <template v-if="c.operations.length"><dt>操作</dt><dd><span v-for="o in c.operations" :key="o" class="chip">{{ o }}</span></dd></template>
        <template v-if="c.permissions.length"><dt>权限</dt><dd class="perms">
          <label v-for="p in c.permissions" :key="p" :title="c.issues.length ? '解决上方问题后才能更改授权' : ''">
            <input type="checkbox" :checked="c.granted.includes(p)" :disabled="busy || !!c.issues.length" @change="toggle(c, p)"> {{ p }}</label>
        </dd></template>
      </dl>
    </article>
  </section>
</template>

<style scoped>
.caps { padding-top: 12px }
.heading h1 { display: flex; align-items: center; gap: 10px; margin: 0 }
.heading h1 svg { color: var(--green) }
.caps > p { color: #456459; margin: 14px 0 20px }
.empty-caps pre { background: #fff; padding: 16px 20px; border-radius: 12px; font-size: 14px }
.cap { border: 1px solid var(--line); border-radius: 18px; background: var(--paper); padding: 22px 26px; margin-bottom: 18px }
.cap.off { border-color: #d9a441 }
.cap h2 { margin: 0 }
.cap code { font-size: 13px; background: #fff; padding: 2px 8px; border-radius: 6px; overflow-wrap: anywhere }
.switch { display: flex; align-items: center; gap: 8px; font-size: 14px }
.switch input, .perms input { width: auto; margin: 0 }
.issue { display: flex; gap: 8px; color: #8a5a00; background: #fff6e0; border-radius: 10px; padding: 10px 14px; margin: 12px 0 0; font-size: 14px }
.issue svg { flex: none; width: 18px; height: 18px; margin-top: 2px }
dl { display: grid; grid-template-columns: auto 1fr; gap: 10px 18px; margin: 16px 0 0; font-size: 14px }
dt { color: #456459 } dd { margin: 0 }
.chip { display: inline-block; background: var(--mint); color: #1a433a; border-radius: 999px; padding: 2px 10px; margin: 0 6px 4px 0; font-size: 13px }
.perms { display: flex; flex-wrap: wrap; gap: 8px 18px }
.perms label { display: flex; align-items: center; gap: 6px }
</style>
