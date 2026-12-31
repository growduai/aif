<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Download, Hammer, ScrollText } from 'lucide-vue-next'
import { api, explain, request, type ScaffoldSpec } from './api'
import { render } from './render'

const props = defineProps<{ installed: { id: string; name: string | null; version: string; operations: string[]; enabled: boolean; granted: string[]; permissions: string[]; issues: string[] }[] }>()
const guide = ref<{ protocol: string; steps: string }>(), busy = ref(false), error = ref(''), notice = ref('')
const id = ref(''), name = ref(''), summary = ref(''), language = ref<'python' | 'node'>('python'), description = ref('')
const ops = ref<{ op: string; desc: string }[]>([{ op: '', desc: '' }])
const perms = ref<Record<string, boolean>>({ 'input.read': true, 'output.write': true, 'account.use': false })
const PERMISSIONS: Record<string, string> = { 'input.read': '读取宿主准备的输入文件', 'output.write': '在工作区内写出产物', 'account.use': '使用已登记账号的凭据（经环境变量注入）' }
const spec = computed<ScaffoldSpec | null>(() => {
  const operations: Record<string, string> = {}
  for (const o of ops.value) { if (o.op.trim() && o.desc.trim()) operations[o.op.trim()] = o.desc.trim() }
  if (!id.value.trim() || !name.value.trim() || !Object.keys(operations).length) return null
  return { id: id.value.trim(), name: name.value.trim(), summary: summary.value.trim(), description: description.value, language: language.value, operations, permissions: Object.keys(perms.value).filter(p => perms.value[p]) }
})
async function run(fn: () => Promise<void>) {
  if (busy.value) return
  error.value = ''; notice.value = ''; busy.value = true
  try { await fn() } catch (e) { error.value = explain(e) } finally { busy.value = false }
}
onMounted(() => run(async () => { guide.value = await api('capabilities/guide') }))
function download() {
  const s = spec.value
  if (!s) return
  run(async () => {
    const res = await request('capabilities/scaffold', s)
    const blob = await res.blob()
    const url = URL.createObjectURL(blob); const el = document.createElement('a'); el.href = url; el.download = `${s.id}.zip`; el.click(); setTimeout(() => URL.revokeObjectURL(url), 30000)
    notice.value = `已下载 ${s.id}.zip。解压后先在目录里自测，通过后再用市场页的「从 ZIP 安装」。`
  })
}
const justInstalled = computed(() => props.installed.filter(c => !['aid', 'aiu', 'aik', 'aiv', 'aie'].includes(c.id)))
</script>

<template>
  <div>
    <p role="alert" v-if="error" class="err">{{ error }}</p><p role="status" v-if="notice" class="ok">{{ notice }}</p>
    <p v-if="!guide" class="hint">正在读取指南…</p>
    <template v-if="guide">
      <details class="box" :open="false">
        <summary><ScrollText/> 协议 v1 是什么（先读这个）</summary>
        <div class="markdown" v-html="render(guide.protocol)"></div>
      </details>
      <div class="box markdown" v-html="render(guide.steps)"></div>

      <section class="box form">
        <h3><Hammer/> 第 2 步：生成脚手架</h3>
        <p class="hint">填好下面的表单，下载 ZIP。第一个操作会带一个可运行的示例实现；其余操作在入口里留了待实现的分支。</p>
        <form @submit.prevent="download">
          <div class="row wrap">
            <label>能力 ID<input v-model="id" required pattern="[a-z0-9_-]{1,40}" placeholder="my-cap" aria-label="能力 ID"></label>
            <label>名称<input v-model="name" required maxlength="60" placeholder="我的能力" aria-label="名称"></label>
            <label>语言<select v-model="language" aria-label="语言"><option value="python">Python</option><option value="node">Node.js</option></select></label>
          </div>
          <label class="full">一句话介绍<input v-model="summary" maxlength="120" placeholder="例如：把 Markdown 转成带目录的 HTML" aria-label="一句话介绍"></label>
          <fieldset class="full"><legend>操作（至少一项）</legend>
            <div v-for="(o, i) in ops" :key="i" class="row op">
              <input v-model="o.op" placeholder="操作名，如 md.to_html" pattern="[a-z0-9._]{1,60}" :aria-label="`操作 ${i + 1} 名`">
              <input v-model="o.desc" placeholder="一句话说明" :aria-label="`操作 ${i + 1} 说明`">
              <button type="button" class="plain" :disabled="ops.length <= 1" @click="ops.splice(i, 1)">删除</button>
            </div>
            <button type="button" class="plain" :disabled="ops.length >= 12" @click="ops.push({ op: '', desc: '' })">添加操作</button>
          </fieldset>
          <fieldset class="full"><legend>权限（只勾真正需要的）</legend>
            <label v-for="(d, p) in PERMISSIONS" :key="p" class="perm"><input type="checkbox" v-model="perms[p]"> <code>{{ p }}</code> {{ d }}</label>
          </fieldset>
          <details class="full">
            <summary>详细说明（Markdown，可留空后手改；能力市场会原样展示）</summary>
            <textarea v-model="description" rows="8" placeholder="### 做什么&#10;…&#10;### 输入与输出&#10;…&#10;### 外部影响&#10;无 / 会在平台创建草稿" aria-label="详细说明"></textarea>
          </details>
          <div class="row"><span class="spacer"></span><button class="primary" :disabled="busy || !spec"><Download/> 下载脚手架 ZIP</button></div>
          <p v-if="!spec" class="hint">ID、名称和至少一个完整操作填好后才能生成。</p>
        </form>
      </section>

      <section class="box">
        <h3>第 4 步之后：自测 → 安装 → 启用授权 → 试运行</h3>
        <ol class="hint">
          <li>解压，在目录里执行 <code>python test/selftest.py</code>（Node 版为 <code>node test/selftest.mjs</code>）。看到「自测通过」。</li>
          <li>把目录打成 ZIP（<code>capability.toml</code> 在压缩包根），到「市场」页点「从 ZIP 安装」。</li>
          <li>在「已安装」里找到它：启用、逐项授权、核对说明。</li>
          <li>回到「市场」页点「试运行」，用示例输入跑一次，下载产物核对。</li>
          <li>到人物页「这个数字人的能力」勾选加载；之后可在任务里用工具步骤调用。想让自动编排或专门界面使用它，需要开发者在 AIP 登记该操作（见指南第 7 步）。</li>
        </ol>
        <p v-if="justInstalled.length" class="hint">已安装的自制能力：{{ justInstalled.map(c => `${c.name || c.id}（${c.enabled ? '已启用' : '未启用'}${c.issues.length ? '，有问题' : ''}）`).join('、') }}。</p>
      </section>
    </template>
  </div>
</template>

<style scoped>
.box { border: 1px solid var(--line); border-radius: 18px; background: var(--paper); padding: 16px 22px; margin-bottom: 14px; font-size: 14px }
.box h3 { display: flex; align-items: center; gap: 8px; margin: 0 0 8px; font-size: 16px }
details.box summary { display: flex; align-items: center; gap: 8px; cursor: pointer; font-size: 16px; font-weight: 600; padding: 4px 0 }
details.box[open] summary { margin-bottom: 10px }
.hint { color: #456459; font-size: 14px }
.hint li { margin: 4px 0 }
.err { color: #8a2a22; background: #fde2df; border-radius: 10px; padding: 10px 14px }
.ok { color: #1a433a; background: var(--mint); border-radius: 10px; padding: 10px 14px }
.form label { display: flex; flex-direction: column; gap: 4px; font-size: 13px; flex: 1 1 160px }
.form .full, fieldset { flex-basis: 100%; width: 100% }
.form label.full { margin-top: 10px }
fieldset { border: 1px dashed var(--line); border-radius: 12px; margin: 12px 0 0; padding: 10px 14px }
legend { font-size: 13px; color: #456459 }
.op { margin: 6px 0; gap: 8px }
.op input:first-child { flex: 0 1 200px }
.perm { display: flex; align-items: center; gap: 6px; margin-right: 14px; font-size: 14px }
.perm input { width: auto; margin: 0 }
textarea { width: 100%; margin-top: 8px }
</style>
