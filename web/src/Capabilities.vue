<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { AlertTriangle, ChevronDown, ChevronUp, Hammer, Play, Puzzle, RefreshCw, ShoppingBag, Trash2, Users } from 'lucide-vue-next'
import MarketPane from './MarketPane.vue'
import MakePane from './MakePane.vue'
import { api, explain, request, type BuiltinCapability, type Capability } from './api'
import { render } from './render'

const emit = defineEmits<{ back: [] }>()
const rows = ref<Capability[]>(), builtins = ref<BuiltinCapability[]>(), busy = ref(false), error = ref(''), notice = ref('')
const openId = ref(''), readmeFor = ref(''), builtinOpen = ref('')
const tab = ref<'market' | 'installed' | 'make'>('market'), focus = ref('')
function manage(id: string) { focus.value = id; tab.value = 'market' }
const current = computed(() => rows.value?.find(c => c.id === openId.value))
const builtinCurrent = computed(() => builtins.value?.find(b => b.id === builtinOpen.value))
async function load() {
  const [caps, list] = await Promise.all([api<Capability[]>('capabilities'), api<BuiltinCapability[]>('capabilities/builtins')])
  rows.value = caps; builtins.value = list
  if (openId.value && !caps.some(c => c.id === openId.value)) openId.value = ''
}
async function run(fn: () => Promise<void>) {
  if (busy.value) return
  error.value = ''; notice.value = ''; busy.value = true
  try { await fn() } catch(e) { error.value = explain(e); await load().catch(() => {}) } finally { busy.value = false }
}
const act = (path: string, body: object, done: string) => run(async () => { rows.value = await (await request(`capabilities/${path}`, body)).json(); notice.value = done })
function source(c: Capability) { return c.root.replace(/[\\/]/g, '/').split('/').slice(-2).join('/') }
function remove(c: Capability) {
  if (confirm(`卸载 ${c.id}？授权记录会一并清除，能力目录本身不会被删除。`)) act(`${c.id}/uninstall`, {}, `已卸载 ${c.id}。`)
}
function toggle(c: Capability, p: string) {
  if (c.issues.length) return
  if (c.granted.includes(p)) act(`${c.id}/revoke`, { permission: p }, `已撤销 ${c.id} 的 ${p}。`)
  else if (confirm(`授权 ${c.id} 使用 ${p}？\n\n${c.permission_docs[p] || ''}\n\n能力进程将获得对应权限，可能读取或写入工作区文件。`)) act(`${c.id}/grant`, { permission: p }, `已授权 ${c.id} 使用 ${p}。`)
}
onMounted(() => run(load))
function toggleEnabled(c: Capability) {
  act(`${c.id}/enabled`, { enabled: !c.enabled }, c.enabled ? `已禁用 ${c.id}。` : `已启用 ${c.id}。`)
}
</script>

<template>
  <section class="caps">
    <div class="row heading"><h1><Puzzle/> 能力市场</h1><span class="spacer"></span>
      <button :disabled="busy" @click="run(load)"><RefreshCw/> 刷新</button></div>
    <nav class="tabs" aria-label="能力页面">
      <button :class="{ on: tab === 'market' }" @click="tab = 'market'"><ShoppingBag/> 市场</button>
      <button :class="{ on: tab === 'installed' }" @click="tab = 'installed'"><Puzzle/> 已安装 <small v-if="rows">{{ rows.length }}</small></button>
      <button :class="{ on: tab === 'make' }" @click="tab = 'make'"><Hammer/> 自己制作</button>
    </nav>
    <p role="alert" v-if="error">{{ error }}</p><p role="status" v-if="notice">{{ notice }}</p>
    <p v-if="!rows && !error">正在读取已安装能力…</p>

    <MarketPane v-if="rows && tab === 'market'" :installed="rows" :focus="focus" @changed="run(load)" @manage="manage" @busy="(v: boolean) => { busy = v; if (!v) run(load) }" />
    <MakePane v-else-if="tab === 'make' && rows" :installed="rows" />

    <template v-if="rows && tab === 'installed'">
      <h2 class="section">外部能力 <small>{{ rows.length }} 个已安装</small></h2>
      <div v-if="!rows.length" class="pane empty-caps">
        <h3>尚未安装外部能力</h3>
        <p>把能力目录（含 capability.toml）打成 ZIP，用右上角「从 ZIP 安装」上传；它会解到工作区 <code>extensions/&lt;id&gt;</code>，默认禁用。也可以在终端执行：</p>
        <pre>aip capability install &lt;能力目录&gt;
aip capability list</pre></div>
      <article v-for="c in rows" :key="c.id" class="cap" :class="{ off: c.issues.length, open: openId === c.id }">
        <button class="cap-head" @click="openId = openId === c.id ? '' : c.id; readmeFor = ''">
          <div class="cap-title"><strong>{{ c.name || c.id }}</strong><code>{{ c.id }} · {{ c.version }}</code>
            <span class="badge" :class="c.enabled ? 'on' : 'off'">{{ c.enabled ? '已启用' : '已禁用' }}</span>
            <span v-if="c.loaded_by.length" class="badge"><Users/> {{ c.loaded_by.length }} 位数字人</span></div>
          <p class="summary">{{ c.summary || c.operation_docs[c.operations[0]] || '这个能力没有提供说明。' }}</p>
          <p v-if="c.issues.length" class="issue"><AlertTriangle/> {{ c.issues.join('；') }}</p>
          <ChevronUp v-if="openId === c.id" class="chev"/><ChevronDown v-else class="chev"/>
        </button>

        <div v-if="openId === c.id && current" class="cap-body">
          <div v-if="current.description" class="markdown" v-html="render(current.description)"></div>
          <p v-else class="hint">清单里没有详细说明。</p>

          <h4>操作 <small>每次调用执行一项</small></h4>
          <table v-if="current.operations.length"><tbody>
            <tr v-for="o in current.operations" :key="o"><td><code>{{ o }}</code></td><td>{{ current.operation_docs[o] || '清单未说明' }}</td></tr>
          </tbody></table>

          <h4>权限 <small>逐项授权；撤销只影响新调用</small></h4>
          <table v-if="current.permissions.length" class="perms"><tbody>
            <tr v-for="p in current.permissions" :key="p">
              <td><code>{{ p }}</code></td><td>{{ current.permission_docs[p] || '清单未说明' }}</td>
              <td class="grant"><label :title="current.issues.length ? '解决上方问题后才能更改授权' : ''">
                <input type="checkbox" :checked="current.granted.includes(p)" :disabled="busy || !!current.issues.length" @change="toggle(current, p)"> {{ current.granted.includes(p) ? '已授权' : '未授权' }}</label></td></tr>
          </tbody></table>
          <p v-else class="hint">这个能力不申请权限。</p>

          <h4>使用情况</h4>
          <dl class="facts">
            <dt>已加载的数字人</dt><dd>{{ current.loaded_by.length ? current.loaded_by.join('、') : '尚未加载给任何数字人。到人物页「能力」勾选加载。' }}</dd>
            <dt>来源</dt><dd><code :title="current.root">{{ source(current) }}</code></dd>
            <template v-if="current.entry"><dt>入口</dt><dd><code>{{ current.entry }}</code></dd></template>
            <template v-if="current.homepage"><dt>主页</dt><dd><a :href="current.homepage" target="_blank" rel="noopener noreferrer">{{ current.homepage }}</a></dd></template>
            <dt>清单摘要</dt><dd>任务输入版本会记录安装时的 capability.toml 摘要，清单被修改后这里会提示重新安装。</dd>
          </dl>

          <div v-if="current.readme" class="readme">
            <button class="plain" @click="readmeFor = readmeFor ? '' : current.id">{{ readmeFor ? '收起 README' : '查看 README' }}</button>
            <div v-if="readmeFor" class="markdown" v-html="render(current.readme)"></div>
          </div>

          <div class="row actions">
            <label class="switch"><input type="checkbox" :checked="current.enabled" :disabled="busy || !!current.issues.length" @change="toggleEnabled(current)"> {{ current.enabled ? '已启用' : '已禁用' }}</label>
            <span class="spacer"></span>
            <button :disabled="busy" @click="manage(current.id)"><Play/> 去市场试运行</button>
            <button :disabled="busy" @click="remove(current)"><Trash2/> 卸载</button>
          </div>
        </div>
      </article>
    </template>

    <template v-if="builtins">
      <h2 class="section">内置能力 <small>随 AIP 提供，按数字人加载</small></h2>
      <div class="list">
        <template v-for="b in builtins" :key="b.id">
          <button class="builtin" @click="builtinOpen = builtinOpen === b.id ? '' : b.id">
            <strong>{{ b.title }}</strong><small>{{ b.description }}</small><span class="spacer"></span>
            <span class="badge" :class="b.core ? 'on' : ''">{{ b.core ? '基本能力 · 不可卸下' : '可选加载' }}</span>
            <ChevronUp v-if="builtinOpen === b.id" class="chev"/><ChevronDown v-else class="chev"/>
          </button>
          <div v-if="builtinOpen === b.id && builtinCurrent" class="cap-body builtin-body markdown" v-html="render(builtinCurrent.details)"></div>
        </template>
      </div>
    </template>
  </section>
</template>

<style scoped>
.caps { padding-top: 12px }
.heading h1 { display: flex; align-items: center; gap: 10px; margin: 0 }
.heading h1 svg { color: var(--green) }
.caps > p { color: #456459; margin: 14px 0 20px }
.tabs { display: flex; gap: 6px; margin: 14px 0 16px; border-bottom: 1px solid var(--line) }
.tabs button { background: none; border: 0; border-bottom: 2px solid transparent; padding: 8px 14px; cursor: pointer; color: #456459; font: inherit; display: flex; align-items: center; gap: 6px }
.tabs button.on { color: #1a433a; border-bottom-color: var(--green); font-weight: 600 }
.tabs small { font-size: 12px }
.section { display: flex; align-items: baseline; gap: 10px; margin: 26px 0 12px; font-size: 18px }
.section small { color: #456459; font-weight: 400; font-size: 13px }
.empty-caps { margin-bottom: 16px }
.empty-caps h3 { margin: 0 0 8px }
.empty-caps pre { background: #fff; padding: 16px 20px; border-radius: 12px; font-size: 14px }
.cap { border: 1px solid var(--line); border-radius: 18px; background: var(--paper); margin-bottom: 14px; overflow: hidden }
.cap.off { border-color: #d9a441 }
.cap.open { border-color: #9fc3b4 }
.cap-head { display: block; width: 100%; text-align: left; background: none; border: 0; padding: 18px 24px 16px; cursor: pointer; color: inherit; font: inherit; position: relative }
.cap-head:hover .cap-title strong { text-decoration: underline }
.cap-title { display: flex; align-items: center; gap: 10px; flex-wrap: wrap }
.cap-title strong { font-size: 17px }
.cap code, .builtin code { font-size: 13px; background: #fff; padding: 2px 8px; border-radius: 6px; overflow-wrap: anywhere }
.summary { margin: 6px 0 0; font-size: 14px; color: #2f4a41; padding-right: 28px }
.chev { position: absolute; right: 18px; top: 20px; width: 18px; color: #456459; flex: none }
.badge { display: inline-flex; align-items: center; gap: 4px; font-size: 12px; padding: 2px 9px; border-radius: 999px; background: #e9efe9; color: #1a433a }
.badge svg { width: 13px }
.badge.on { background: var(--mint); color: #1a433a }
.badge.off { background: #ececec; color: #555 }
.issue { display: flex; gap: 8px; color: #8a5a00; background: #fff6e0; border-radius: 10px; padding: 10px 14px; margin: 12px 0 0; font-size: 14px }
.issue svg { flex: none; width: 18px; height: 18px; margin-top: 2px }
.cap-body { padding: 4px 24px 20px; border-top: 1px solid var(--line); font-size: 14px }
.cap-body h4 { display: flex; align-items: baseline; gap: 10px; margin: 20px 0 8px; font-size: 15px; color: #1a433a }
.cap-body h4 small { color: #456459; font-weight: 400; font-size: 12px }
table { width: 100%; border-collapse: collapse; background: #fff; border-radius: 10px; font-size: 14px }
td { padding: 8px 12px; border-bottom: 1px solid var(--line); vertical-align: top }
tr:last-child td { border-bottom: 0 }
td:first-child { white-space: nowrap; width: 1% }
.grant { width: 1%; white-space: nowrap }
.grant label, .switch { display: flex; align-items: center; gap: 6px }
.grant input, .switch input { width: auto; margin: 0 }
.facts { display: grid; grid-template-columns: auto 1fr; gap: 8px 18px; margin: 0 }
.facts dt { color: #456459 }
.facts dd { margin: 0 }
.hint { color: #456459; font-size: 14px }
.readme { margin-top: 18px }
.readme .markdown { margin-top: 10px; max-height: 420px; overflow: auto; background: #fff; border-radius: 10px; padding: 12px 16px }
.actions { margin-top: 16px }
.switch { font-size: 14px }
.list { display: flex; flex-direction: column; gap: 10px }
.builtin { display: flex; align-items: center; gap: 12px; text-align: left; background: var(--paper); border: 1px solid var(--line); border-radius: 14px; padding: 12px 16px; cursor: pointer; color: inherit; font: inherit; position: relative }
.builtin:hover strong { text-decoration: underline }
.builtin small { color: #456459; flex: 1; min-width: 0 }
.builtin .chev { position: static }
.builtin-body { margin: -6px 0 4px; border: 1px dashed var(--line); border-top: 0; border-radius: 0 0 14px 14px; background: var(--paper) }
</style>
