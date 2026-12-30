<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { Play, X } from 'lucide-vue-next'
import { explain, request, type Capability, type Operation, type TrialResult } from './api'

const props = defineProps<{ capability: string; caps: Capability[] }>()
const emit = defineEmits<{ close: [] }>()
const cap = computed(() => props.caps.find(c => c.id === props.capability))
const operation = ref(''), body = ref('{}'), confirm = ref(false), busy = ref(false), error = ref('')
const result = ref<TrialResult>()
const specs = ref<(Operation & {account:boolean})[]>([])
const spec = computed(() => specs.value.find(s => s.capability === props.capability && s.operation === operation.value))
const needsConfirm = computed(() => spec.value?.external === 'publish')
const needsAccount = computed(() => spec.value?.account)
const platform = ref(''), account = ref('')
watch(() => props.capability, async () => {
  result.value = undefined; error.value = ''; confirm.value = false
  operation.value = cap.value?.operations[0] || ''
  try { specs.value = await (await request('operations')).json() }
  catch(e) { error.value = explain(e) }
}, { immediate: true })
watch([operation,spec], () => {
  result.value = undefined
  platform.value = spec.value?.platforms[0] || ''
  account.value = ''
  const inputs = (spec.value?.input_kinds ?? ['document']).filter(k => !k.startsWith('*')).map(kind => ({kind,path:'in/sample.md',sha256:'$sample'}))
  body.value = JSON.stringify({operation:operation.value,inputs,options:{}},null,2)
}, {immediate:true})
async function run() {
  if (busy.value) return
  if (needsConfirm.value) return
  let payload: { operation:string; options?:Record<string,unknown> }
  try {
    payload = JSON.parse(body.value)
    payload.operation = operation.value
    payload.options ??= {}
    if (platform.value) payload.options.platform = platform.value
    if (needsAccount.value) payload.options.account = account.value
  } catch { error.value = '请求必须是合法 JSON。'; return }
  busy.value = true; error.value = ''; result.value = undefined
  try {
    result.value = await (await request('capabilities/try', { capability: props.capability, request: payload, confirm: confirm.value })).json() as TrialResult
    if (result.value.response?.ok === false) error.value = `能力返回失败：${result.value.response.error?.code} · ${result.value.response.error?.message}`
  } catch (e) { error.value = explain(e) } finally { busy.value = false }
}
function download(path: string) {
  const name = path.split('/').pop() || path
  request(`capabilities/trials/${result.value!.trial}/files/${encodeURIComponent(name)}`).then(r => r.blob()).then(blob => {
    const url = URL.createObjectURL(blob); const el = document.createElement('a'); el.href = url; el.download = name; el.click(); setTimeout(() => URL.revokeObjectURL(url), 30000)
  }).catch(e => { error.value = explain(e) })
}
</script>

<template>
  <section class="try" aria-label="试运行">
    <div class="row"><h4><Play/> 试运行 {{ cap?.name || cap?.id }}</h4><span class="spacer"></span><button class="plain" @click="emit('close')"><X/> 收起</button></div>
    <p class="hint">按协议调用一次：服务端在 <code>staging/trials/</code> 下建任务目录并准备示例输入 <code>in/sample.md</code>（请求里用 <code>"sha256": "$sample"</code> 引用它）。产物可以下载；外部提交须从任务入口确认。</p>
    <form class="row wrap" @submit.prevent="run">
      <select aria-label="操作" v-model="operation"><option v-for="o in cap?.operations" :key="o" :value="o">{{ o }}</option></select>
      <select v-if="spec?.platforms.length" aria-label="平台" v-model="platform"><option v-for="name in spec.platforms" :key="name">{{ name }}</option></select>
      <input v-if="needsAccount" aria-label="账号引用" v-model.trim="account" placeholder="已登记的账号引用" required>
      <small v-if="needsConfirm">请在任务中审核并确认外部提交。</small>
      <span class="spacer"></span>
      <button class="primary" :disabled="busy || (needsConfirm && !confirm)">{{ busy ? '运行中…' : '运行' }}</button>
    </form>
    <div class="split">
      <textarea v-model="body" rows="14" spellcheck="false" aria-label="请求 JSON" :disabled="busy"></textarea>
      <div class="out">
        <p v-if="needsAccount" class="hint">账号类操作：<code>options.platform</code> 与 <code>options.account</code> 对应 CLI 登记的账号引用（如 <code>wechat</code> / <code>main</code>），凭据经环境变量注入，不会出现在请求里。</p>
        <p role="alert" v-if="error" class="err">{{ error }}</p>
        <template v-if="result">
          <p v-if="result.error" class="err">宿主拒绝：{{ result.error.code }} · {{ result.error.message }}</p>
          <template v-if="result.response">
            <p v-if="result.response.ok"><strong>成功</strong>，{{ result.response.artifacts?.length || 0 }} 个产物：</p>
            <ul v-if="result.response.artifacts?.length" class="files">
              <li v-for="a in result.response.artifacts" :key="a.path"><code>{{ a.kind }}</code><span :title="a.sha256">{{ a.path }}</span><button @click="download(a.path)">下载</button></li>
            </ul>
            <pre>{{ JSON.stringify(result.response, null, 2) }}</pre>
          </template>
        </template>
      </div>
    </div>
  </section>
</template>

<style scoped>
.try { border: 1px solid #9fc3b4; border-radius: 18px; background: var(--paper); padding: 16px 20px; margin: 6px 0 18px }
.try h4 { display: flex; align-items: center; gap: 8px; margin: 0; font-size: 15px }
.hint { color: #456459; font-size: 13px; margin: 8px 0 }
.split { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; margin-top: 10px }
textarea { font-family: ui-monospace, Consolas, monospace; font-size: 13px }
.out { min-width: 0; font-size: 14px }
.out pre { max-height: 420px; overflow: auto; background: #fff; border-radius: 10px; padding: 10px 14px; font-size: 12px }
.err { color: #8a2a22; background: #fde2df; border-radius: 10px; padding: 10px 14px }
.files { list-style: none; padding: 0; margin: 8px 0; font-size: 14px }
.files li { display: flex; gap: 10px; align-items: center; padding: 6px 0; border-bottom: 1px solid var(--line) }
.files span { flex: 1; overflow-wrap: anywhere }
.confirm { display: flex; align-items: center; gap: 6px; font-size: 14px }
.confirm input { width: auto; margin: 0 }
.wrap { margin-top: 8px }
@media (max-width: 900px) { .split { grid-template-columns: 1fr } }
</style>
