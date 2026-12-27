<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { AlertTriangle, ChevronDown, ChevronUp, FolderOpen, PackageOpen, Play, Puzzle, ShoppingBag } from 'lucide-vue-next'
import TryPanel from './TryPanel.vue'
import { api, explain, request, type Capability, type MarketItem } from './api'
import { render } from './render'

const props = defineProps<{ installed: Capability[]; focus: string }>()
const emit = defineEmits<{ changed: []; manage: [id: string]; busy: [v: boolean] }>()
const rows = ref<MarketItem[]>(), busy = ref(false), error = ref(''), notice = ref(''), openId = ref('')
const pickZip = ref<HTMLInputElement>()
const dirPath = ref(''), installFor = ref('')
const tryFor = ref('')
const known = computed(() => (rows.value || []).filter(m => m.provider !== '自制或第三方'))
const custom = computed(() => (rows.value || []).filter(m => m.provider === '自制或第三方'))
async function load() { rows.value = await api<MarketItem[]>('capabilities/market') }
async function run<T>(fn: () => Promise<T>, done?: string) {
  if (busy.value) return
  error.value = ''; notice.value = ''; busy.value = true; emit('busy', true)
  try { await fn(); if (done) notice.value = done } catch (e) { error.value = explain(e) } finally { busy.value = false; emit('busy', false) }
}
onMounted(() => run(load))
watch(() => [props.focus, rows.value], () => {
  const m = rows.value?.find(x => x.id === props.focus)
  if (!m) return
  openId.value = m.id
  tryFor.value = m.ready ? m.id : ''
}, { immediate: true })
function status(m: MarketItem) {
  if (!m.installed) return { text: '未安装', cls: 'off' }
  if (m.issues.length) return { text: '有问题', cls: 'warn' }
  if (!m.enabled) return { text: '已安装 · 未启用', cls: 'off' }
  if (!m.ready) return { text: '待授权', cls: 'warn' }
  return { text: '可用', cls: 'on' }
}
async function onZip(e: Event) {
  const file = (e.target as HTMLInputElement).files?.[0]
  if (!file) return
  await run(async () => {
    const form = new FormData(); form.append('package', file)
    const caps = await (await request('capabilities/install', form)).json() as Capability[]
    notice.value = `已安装 ${file.name}，默认禁用。到「已安装」里核对并启用、授权。`
    const added = caps.find(c => !props.installed.some(o => o.id === c.id))
    if (added) openId.value = added.id
    emit('changed'); await load()
  })
  if (pickZip.value) pickZip.value.value = ''
}
async function installDir(m: MarketItem) {
  const path = dirPath.value.trim()
  if (!path) return
  await run(async () => {
    await request('capabilities/install-dir', { path })
    notice.value = `已从 ${path} 安装 ${m.id}，默认禁用。到「已安装」里启用、授权。`
    dirPath.value = ''; installFor.value = ''
    emit('changed'); await load()
  })
}
</script>

<template>
  <div>
    <div class="row toolbar">
      <input hidden ref="pickZip" type="file" accept=".zip" @change="onZip">
      <button :disabled="busy" @click="pickZip?.click()"><PackageOpen/> 从 ZIP 安装</button>
      <span class="spacer"></span>
    </div>
    <p class="lead">市场列出 AIP 系列能力和你自己安装的能力。系列能力随各自的仓库分发，拿到目录后在这里安装；自己做的能力在「自己制作」页生成脚手架。</p>
    <p role="alert" v-if="error">{{ error }}</p><p role="status" v-if="notice">{{ notice }}</p>
    <p v-if="!rows && !error">正在读取市场…</p>

    <template v-if="rows">
      <h2 class="section"><ShoppingBag/> AIP 系列 <small>{{ known.length }} 项</small></h2>
      <div class="grid">
        <article v-for="m in known" :key="m.id" class="card" :class="{ open: openId === m.id }">
          <button class="head" @click="openId = openId === m.id ? '' : m.id">
            <div class="row"><strong>{{ m.name }}</strong><code>{{ m.id }}</code><span class="spacer"></span><span class="badge" :class="status(m).cls">{{ status(m).text }}</span></div>
            <p>{{ m.summary }}</p>
            <div class="ops"><span v-for="o in m.operations" :key="o" class="chip" :class="{ reg: m.registered.includes(o) }" :title="m.registered.includes(o) ? '已在 AIP 登记：有专门界面或编排入口' : ''">{{ o }}</span></div>
            <ChevronUp v-if="openId === m.id" class="chev"/><ChevronDown v-else class="chev"/>
          </button>
          <div v-if="openId === m.id" class="body">
            <div class="markdown" v-html="render(m.description)"></div>
            <dl class="facts">
              <dt>来源</dt><dd>{{ m.source_hint }}</dd>
              <dt v-if="m.registered.length">界面入口</dt><dd v-if="m.registered.length">{{ m.registered.join('、') }} 已登记，会出现在对应的制作与分发入口</dd>
              <dt v-if="m.loaded_by.length">已加载给</dt><dd v-if="m.loaded_by.length">{{ m.loaded_by.join('、') }}</dd>
            </dl>
            <p v-for="i in m.issues" :key="i" class="issue"><AlertTriangle/> {{ i }}</p>
            <div class="row actions">
              <template v-if="!m.installed">
                <button :disabled="busy" @click="installFor = installFor === m.id ? '' : m.id"><FolderOpen/> 从本机目录安装</button>
              </template>
              <template v-else>
                <button class="primary" @click="emit('manage', m.id)">管理</button>
                <button v-if="m.ready" :class="{ plain: !!tryFor }" @click="tryFor = tryFor === m.id ? '' : m.id"><Play/> 试运行</button>
                <span v-else class="hint">先在「管理」里启用并授权，才能试运行</span>
              </template>
            </div>
            <form v-if="installFor === m.id" class="row install" @submit.prevent="installDir(m)">
              <input v-model="dirPath" required placeholder="能力目录的绝对路径，例如 F:\ai\mrep\repo\aiv" aria-label="能力目录">
              <button class="primary" :disabled="busy || !dirPath.trim()">安装</button>
              <small>目录里要有 capability.toml 与入口程序；安装只登记路径，不复制文件。</small>
            </form>
            <TryPanel v-if="tryFor === m.id && installed.some(c => c.id === m.id)" :capability="m.id" :caps="installed" @close="tryFor = ''" />
          </div>
        </article>
      </div>

      <h2 class="section"><Puzzle/> 自制与第三方 <small>{{ custom.length }} 项</small></h2>
      <div v-if="!custom.length" class="pane empty">
        <p>还没有自己做的能力。到「自己制作」页按步骤生成脚手架，自测通过后用上方「从 ZIP 安装」。</p>
      </div>
      <div class="grid">
        <article v-for="m in custom" :key="m.id" class="card" :class="{ open: openId === m.id }">
          <button class="head" @click="openId = openId === m.id ? '' : m.id">
            <div class="row"><strong>{{ m.name }}</strong><code>{{ m.id }}</code><span class="spacer"></span><span class="badge" :class="status(m).cls">{{ status(m).text }}</span></div>
            <p>{{ m.summary }}</p>
            <div class="ops"><span v-for="o in m.operations" :key="o" class="chip" :class="{ reg: m.registered.includes(o) }">{{ o }}</span></div>
            <ChevronUp v-if="openId === m.id" class="chev"/><ChevronDown v-else class="chev"/>
          </button>
          <div v-if="openId === m.id" class="body">
            <div v-if="m.description" class="markdown" v-html="render(m.description)"></div>
            <p v-else class="hint">这个能力没有提供说明。</p>
            <dl class="facts"><dt>来源</dt><dd><code>{{ m.source_hint }}</code></dd><dt v-if="m.loaded_by.length">已加载给</dt><dd v-if="m.loaded_by.length">{{ m.loaded_by.join('、') }}</dd></dl>
            <p v-for="i in m.issues" :key="i" class="issue"><AlertTriangle/> {{ i }}</p>
            <div class="row actions">
              <button class="primary" @click="emit('manage', m.id)">管理</button>
              <button v-if="m.ready" :class="{ plain: !!tryFor }" @click="tryFor = tryFor === m.id ? '' : m.id"><Play/> 试运行</button>
            </div>
            <TryPanel v-if="tryFor === m.id && installed.some(c => c.id === m.id)" :capability="m.id" :caps="installed" @close="tryFor = ''" />
          </div>
        </article>
      </div>
    </template>
  </div>
</template>

<style scoped>
.toolbar { margin-bottom: 8px }
.lead { color: #456459; margin: 12px 0 18px; font-size: 14px }
.section { display: flex; align-items: baseline; gap: 10px; margin: 24px 0 12px; font-size: 18px }
.section small { color: #456459; font-weight: 400; font-size: 13px }
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(320px, 1fr)); gap: 14px }
.card { border: 1px solid var(--line); border-radius: 18px; background: var(--paper); overflow: hidden; align-self: start }
.card.open { border-color: #9fc3b4; grid-column: 1 / -1 }
.head { display: block; width: 100%; text-align: left; background: none; border: 0; padding: 16px 20px; cursor: pointer; color: inherit; font: inherit; position: relative }
.head:hover strong { text-decoration: underline }
.head p { margin: 6px 0 8px; font-size: 14px; color: #2f4a41; padding-right: 24px }
.head code { font-size: 12px; background: #fff; padding: 2px 8px; border-radius: 6px }
.chev { position: absolute; right: 16px; top: 18px; width: 18px; color: #456459 }
.ops { display: flex; flex-wrap: wrap; gap: 6px }
.chip { display: inline-block; background: #eceff0; color: #2f4a41; border-radius: 999px; padding: 2px 10px; font-size: 12px }
.chip.reg { background: var(--mint); color: #1a433a }
.badge { font-size: 12px; padding: 2px 9px; border-radius: 999px; background: #e9efe9; color: #1a433a; white-space: nowrap }
.badge.on { background: var(--mint) } .badge.off { background: #ececec; color: #555 } .badge.warn { background: #fff1d6; color: #7a5200 }
.body { padding: 4px 20px 18px; border-top: 1px solid var(--line); font-size: 14px }
.facts { display: grid; grid-template-columns: auto 1fr; gap: 6px 18px; margin: 12px 0; font-size: 14px }
.facts dt { color: #456459 } .facts dd { margin: 0 }
.issue { display: flex; gap: 8px; color: #8a5a00; background: #fff6e0; border-radius: 10px; padding: 10px 14px; margin: 10px 0 0; font-size: 14px }
.issue svg { width: 18px; height: 18px; flex: none }
.actions { margin-top: 14px }
.install { margin-top: 10px; padding: 10px 12px; border: 1px dashed var(--line); border-radius: 12px }
.install input { flex: 1 }
.install small { flex-basis: 100%; color: #456459 }
.hint { color: #456459; font-size: 14px }
.empty { margin-bottom: 14px }
.spacer { flex: 1 }
</style>
