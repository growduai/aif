<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Check, History, Upload } from 'lucide-vue-next'
import { date, explain, request, type Capability, type Detail, type Operation, type Person, type Production, type ProductionStage, type Studio, type TaskDetail as TaskDetailData } from './api'
import TaskDetail from './TaskDetail.vue'

const props = defineProps<{ person: Person; detail: Detail; reload: () => Promise<void> }>()
const emit = defineEmits<{ busy: [value: boolean] }>()
const id = props.person.person_id, path = `people/${id}`
const data = ref<Studio>(), busy = ref(false), error = ref(''), notice = ref('')
type Role = keyof typeof labels
const role = ref<Role>('voice'), url = ref(''), productions = ref<Production[]>([]), tasks = ref<Record<string,unknown>[]>([])
const provider = ref(''), model = ref(''), voice = ref(''), prompt = ref(''), file = ref<File>(), pick = ref<HTMLInputElement>()
const note = ref(''), importRole = ref<Role>('voice'), openTask = ref('')
const personCaps = ref<Record<string, boolean>>({}), ops = ref<Operation[]>([]), articleTitle = ref(''), articleFiles = ref<FileList>(), articlePick = ref<HTMLInputElement>()
const articleOp = computed(() => ops.value.find(o => o.capability === 'aid' && o.operation === 'article.adapt'))
const personLoaded = (id: string) => personCaps.value[id] === true
const caps = ref<Capability[]>([]), prodTitle = ref(''), prodFile = ref<File>(), prodPick = ref<HTMLInputElement>()
const aiv = computed(() => caps.value.find(c => c.id === 'aiv'))
// 与 CLI `aip production create` 的前提一致：aiv 已安装、启用、清单无问题并授予全部声明权限
const aivReady = computed(() => {
  const v = aiv.value
  return !!v && v.enabled && !v.issues.length && v.operations.includes('script.propose') && v.permissions.every(p => v.granted.includes(p)) && personLoaded('aiv')
})
const labels = { voice: '声音', portrait: '形象', brand: '品牌名', logo: '标识', intro: '片头', outro: '片尾' }
const channel: Record<string,string> = { brand: 'chat', voice: 'tts', portrait: 'image', logo: 'image', intro: 'video', outro: 'video' }
const accept: Record<Role,string> = { voice: '.wav,.mp3', portrait: '.png', brand: '.txt', logo: '.png', intro: '.mp4', outro: '.mp4' }
const step = computed(() => data.value?.steps[role.value])
const ready = computed(() => data.value?.confirmed === 6)
const models = computed(() => (data.value?.providers.find(p => p.id === provider.value)?.models as Record<string,string> | undefined)?.[channel[importRole.value]]?.split(',').filter(Boolean) || [])
const options = computed(() => data.value?.providers.filter((p: Studio['providers'][number]) => p.models[channel[importRole.value]] && !p.issues?.length) || [])
function clear() { error.value = ''; notice.value = '' }
async function run(fn: () => Promise<void>) {
  if (busy.value) return
  clear(); busy.value = true; emit('busy', true)
  try { await fn() } catch(e) { error.value = explain(e) } finally { busy.value = false; emit('busy', false) }
}
async function loadTasks() {
  tasks.value = await (await request(`${path}/tasks`)).json()
}
async function loadProductions() {
  productions.value = await (await request(`${path}/productions`)).json()
}
// 任务动作会改变制作阶段（接受口播稿、完成任务），列表一起刷新
async function reloadLists() { await loadTasks(); await loadProductions() }
async function load() {
  data.value = await (await request(`${path}/studio`)).json()
  ops.value = await (await request('operations')).json()
  personCaps.value = Object.fromEntries(((await (await request(`${path}/capabilities`)).json()) as { id: string; loaded: boolean }[]).map(c => [c.id, c.loaded]))
  caps.value = await (await request('capabilities')).json()
  await loadProductions()
  tasks.value = await (await request(`${path}/tasks`)).json()
}
async function preview() {
  if (url.value) URL.revokeObjectURL(url.value)
  url.value = ''
  const c = step.value?.candidate
  if (!c) return
  const blob = await (await request(`${path}/studio/${role.value}/preview?candidate=${c}`)).blob()
  url.value = URL.createObjectURL(blob)
}
onMounted(() => run(async () => { await load(); await preview() }))
watch(role, () => run(preview))
onBeforeUnmount(() => { if (url.value) URL.revokeObjectURL(url.value) })
function confirm() {
  const c = step.value?.candidate
  if (!c) return
  run(async () => { await apply(`${path}/studio/confirm`, { role: role.value, candidate: c }); notice.value = `已确认${labels[role.value]}。` })
}
function select(candidate: string) {
  run(async () => { await apply(`${path}/studio/select`, { role: role.value, candidate }); notice.value = '已选回该候选，请预览后重新确认。' })
}
async function apply(url: string, body: object) {
  const res = await request(url, body)
  data.value = await res.json()
  await preview(); await props.reload()
}
const references = ref<Role[]>([])
const referenceChoices = computed(() => {
  const supported = options.value.find(p => p.id === provider.value)?.references?.[model.value]
  const allowed:Role[] = importRole.value === 'logo' ? ['portrait','brand']
    : ['intro','outro'].includes(importRole.value) ? ['portrait','brand','logo'] : []
  return allowed.filter(k => Array.isArray(supported) && supported.includes(k) && data.value?.steps[k].valid)
})
watch(importRole, () => {
  provider.value = model.value = prompt.value = ''
  file.value = undefined
  if (pick.value) pick.value.value = ''
})
watch(provider, () => { model.value = '' })
watch([provider, model, importRole], () => { references.value = [] })
function generateCandidate() {
  const selected = importRole.value
  const refs = referenceChoices.value.filter(k => references.value.includes(k))
  if (!window.confirm(`向 ${provider.value} / ${model.value} 发送${labels[selected]}提示词${selected==='voice'?'和音色 ID':''}${refs.length ? '，附带已确认的'+refs.map(k=>labels[k]).join('、'):''}？本次调用可能产生费用。`)) return
  const recipe = { provider: provider.value, model: model.value, prompt: prompt.value,
    voice_id: selected === 'voice' ? voice.value : undefined, references: refs }
  run(async () => {
    role.value = selected
    await apply(path + '/studio/generate', {role:selected, recipe, allow_remote:true})
    notice.value = '已生成' + labels[selected] + '候选，请预览后确认。'
  })
}
function importCandidate() {
  const f = file.value
  if (!f || !provider.value || !model.value || !prompt.value.trim() || (importRole.value === 'voice' && !voice.value.trim())) return
  run(async () => {
    const form = new FormData()
    form.append('recipe', new Blob([JSON.stringify({ role: importRole.value, provider: provider.value, model: model.value, prompt: prompt.value, voice_id: importRole.value === 'voice' ? voice.value : undefined })], { type: 'application/json' }))
    form.append('file', f)
    await apply(`${path}/studio/import`, form)
    role.value = importRole.value; file.value = undefined
    if (pick.value) pick.value.value = ''
    notice.value = `已导入${labels[role.value]}候选，请预览后确认。`
  })
}
function createArticle() {
  const files = articleFiles.value
  const platform = articleOp.value?.platforms[0]
  if (!files?.length || !platform) return
  run(async () => {
    const form = new FormData()
    form.append('platform', platform)
    if (articleTitle.value.trim()) form.append('title', articleTitle.value.trim())
    for (const f of files) form.append('file', f)
    const task = await (await request(`${path}/tasks/article`, form)).json() as TaskDetailData
    articleTitle.value = ''; articleFiles.value = undefined
    if (articlePick.value) articlePick.value.value = ''
    await loadTasks(); openTask.value = task.task.task_id; notice.value = '图文任务已创建并运行。'
  })
}
function onArticlePick(e: Event) { articleFiles.value = (e.target as HTMLInputElement).files ?? undefined }
// 新建制作：来源文档 → aiv script.propose，口播稿进入任务详情的审核
function createProduction() {
  const f = prodFile.value
  if (!f) return
  run(async () => {
    const form = new FormData()
    if (prodTitle.value.trim()) form.append('title', prodTitle.value.trim())
    form.append('file', f)
    const r = await (await request(`${path}/tasks/production`, form)).json()
    prodTitle.value = ''; prodFile.value = undefined
    if (prodPick.value) prodPick.value.value = ''
    await reloadLists(); openTask.value = r.task_id
    notice.value = '制作已创建，口播稿任务正在运行。'
  })
}
function onProductionPick(e: Event) { prodFile.value = (e.target as HTMLInputElement).files?.[0] }
// 继续：推进到下一个人工门，由服务端决定打开哪个任务
type Take = { candidate_id:string; provider_id:string; status:string; created_at:string; note?:string }
const narrationTask = ref(''), takes = ref<Take[]>([]), playing = ref(''), sound = ref('')
function stopPreview() {
  if (sound.value) URL.revokeObjectURL(sound.value)
  sound.value = playing.value = ''
}
onBeforeUnmount(stopPreview)
function narration(task:string, action = '', candidate = '') {
  const base = path + '/tasks/' + task + '/narration'
  const note = action === 'reject' ? promptReason() : ''
  if (action === 'reject' && !note) return
  if (action === 'accept' && !window.confirm('将此配音用于本次制作？')) return
  const allow_remote = action === 'remote'
  if (allow_remote && !window.confirm('允许本次将已审核口播稿发送给配置的语音服务吗？可能产生费用。')) return
  if (allow_remote) action = 'generate'
  run(async () => {
    stopPreview()
    if (action === 'preview') {
      sound.value = URL.createObjectURL(await (await request(base + '/' + candidate)).blob())
      playing.value = candidate
      return
    }
    const response = await request(base, action ? {action, candidate, note, allow_remote} : undefined)
    takes.value = (await response.json()).candidates
    narrationTask.value = task
    if (action === 'accept') notice.value = '已采用配音，点「继续」进入分镜。'
  })
}
function promptReason() { return window.prompt('请填写退回配音的原因')?.trim() }
function resumeProduction(pid: string) {
  run(async () => {
    const r = await (await request(`${path}/productions/${pid}/resume`, {})).json()
    await reloadLists()
    stopPreview(); narrationTask.value = ""
    if (r.open_task) openTask.value = r.open_task
    const missing = r.pending && r.pending.kind === 'material' ? r.pending.missing : []
    notice.value = `制作已推进到「${stageTitle(r.production)}」。`
      + (missing.length ? ` 还缺：${missing.map((m: {item:string}) => m.item).join('、')}。` : '')
  })
}
function save() {
  run(async () => { await apply(`${path}/studio/save`, { message: note.value }); note.value = ''; notice.value = '已保存人物提交。' })
}
function onPick(e: Event) { file.value = (e.target as HTMLInputElement).files?.[0] }
const states: Record<string,string> = { Running: '进行中', Paused: '已暂停', NeedsHuman: '待人工处理', ReviewRequired: '待审核', Completed: '已完成', Failed: '失败', Cancelled: '已取消' }
function state(s: unknown) { return states[s as string] || s }
const pstatus: Record<string,string> = { active: '进行中', paused: '已暂停', completed: '已完成' }
// 阶段叫什么由能力清单决定：页面不内置阶段名。
function stageTitle(p: Production | undefined) {
  const id = p?.stage
  const found = (p?.stages || []).find((s: ProductionStage) => s.stage_id === id)
  return found?.title || id || ''
}
// 还缺上游材料的那一步：材料挂在它的上游任务上，页面照着显示。
function pendingTask(p: Production) {
  for (const s of p.stages || []) {
    if (s.needs && s.needs.length) return s.context_task_id || s.task_id || ''
  }
  return ''
}
</script>

<template>
  <div class="workshop">
    <div class="row"><h2>素材工作室 <small v-if="data">{{ data.confirmed }} / {{ data.total }} 项已确认</small></h2><span class="spacer"></span>
      <form v-if="ready || data?.saved" class="row" @submit.prevent="save"><input aria-label="版本说明" v-model="note" required maxlength="200" placeholder="版本说明"><button class="primary" :disabled="busy || !ready || !note.trim()">保存人物提交</button></form>
    </div>
    <p>按顺序确认六项素材。预览和对比不改变当前选择；替换上游素材后，引用它的环节需要重新确认。</p>
    <p role="alert" v-if="error">{{ error }}</p><p role="status" v-if="notice">{{ notice }}</p>
    <div v-if="data" class="steps">
      <button v-for="(label, key) in labels" :key="key" :disabled="busy" :aria-current="key===role ? 'true' : undefined" @click="role = key; importRole = key; clear()">
        <Check v-if="data.steps[key].valid"/><i v-else></i>{{ label }}<small>{{ !data.steps[key].candidate ? '待添加' : data.steps[key].valid ? '已确认' : data.steps[key].confirmed ? '需重新确认' : '待确认' }}</small>
      </button>
    </div>
    <section v-if="step" class="panel">
      <div class="pair">
        <div class="stage">
          <img v-if="url && role!=='voice' && role!=='intro' && role!=='outro'" :src="url" alt="候选预览">
          <video v-else-if="url && role!=='voice'" :src="url" controls muted></video>
          <audio v-else-if="url" :src="url" controls></audio>
          <p v-else>还没有候选，可在下方导入文件或生成。</p>
        </div>
        <div>
          <h3>{{ labels[role] }} · {{ step.candidate ? step.valid ? '已确认' : step.confirmed ? '需要重新确认' : '待确认' : '待添加' }}</h3>
          <dl v-if="step.candidate">
            <dt>来源</dt><dd>{{ step.imported ? '本地导入' : '供应商生成' }} · {{ step.recipe?.provider }} / {{ step.recipe?.model }}</dd>
            <dt v-if="step.recipe?.voice_id">音色</dt><dd v-if="step.recipe?.voice_id">{{ step.recipe?.voice_id }}</dd>
            <dt>配方</dt><dd class="prompt">{{ step.recipe?.prompt }}</dd>
            <dt v-if="Object.keys(step.sources ?? {}).length">引用</dt><dd v-if="Object.keys(step.sources ?? {}).length">{{ Object.keys(step.sources ?? {}).map(k => labels[k as keyof typeof labels]).join('、') }}</dd>
          </dl>
          <button class="primary" :disabled="busy || !step.candidate || step.valid" @click="confirm">确认此候选</button>
          <div v-if="data?.history[role]?.length" class="list"><small><History/> 历史候选</small>
            <div v-for="c in data.history[role]" :key="c.candidate" class="row"><small>{{ c.candidate.slice(-6) }}</small>{{ c.recipe?.model }}<span class="spacer"></span>
              <button :disabled="busy || c.candidate===step.candidate" @click="select(c.candidate)">选回</button></div>
          </div>
        </div>
      </div>
      <h3>添加素材候选</h3><p>导入文件不会调用供应商。生成前请核对模型和参考素材，品牌名请导入文本文件。</p>
      <input hidden ref="pick" type="file" :accept="accept[importRole]" @change="onPick">
      <form @submit.prevent="importCandidate"><fieldset class="row wrap" :disabled="busy">
        <select aria-label="环节" v-model="importRole"><option v-for="(label, key) in labels" :key="key" :value="key">{{ label }}</option></select>
        <select aria-label="供应商" v-model="provider" required><option value="" disabled>供应商</option><option v-for="p in options" :key="p.id" :value="p.id">{{ p.id }}</option></select>
        <select aria-label="模型" v-model="model" required><option value="" disabled>模型</option><option v-for="m in models" :key="m" :value="m">{{ m }}</option></select>
        <input v-if="importRole==='voice'" aria-label="音色 ID" v-model="voice" required maxlength="120" placeholder="音色 ID">
        <input aria-label="配方说明" v-model="prompt" required maxlength="2000" placeholder="生成提示词或导入来源说明">
        <button type="button" :disabled="busy" @click="pick?.click()"><Upload/> {{ file ? file.name : '选择文件' }}</button>
        <button :disabled="!file">导入候选</button>
        <template v-if="importRole!=='brand'">
          <label v-for="k in referenceChoices" :key="k"><input type="checkbox" v-model="references" :value="k">参考{{ labels[k] }}</label>
          <button type="button" class="primary" @click="generateCandidate"
            :disabled="!models.includes(model) || model==='import' || !prompt.trim() || (importRole==='voice' && !voice.trim())">生成候选</button>
          <small v-if="!options.some(p => p.models[channel[importRole]] !== 'import')">请先配置支持此环节的媒体服务。</small>
        </template>
        </fieldset>
      </form>
    </section>
    <section class="panel">
      <h3>制作记录</h3>
      <form v-if="aiv" class="row wrap article" @submit.prevent="createProduction">
        <template v-if="aivReady">
          <input aria-label="制作标题" v-model="prodTitle" maxlength="200" placeholder="标题，留空为「统一制作」">
          <input hidden ref="prodPick" type="file" accept=".md,.txt" @change="onProductionPick">
          <button type="button" @click="prodPick?.click()"><Upload/> {{ prodFile ? prodFile.name : '选择来源文档' }}</button>
          <button class="primary" :disabled="busy || !prodFile">新建制作</button>
          <small>选一篇 .md 或 .txt，aiv 据此生成口播稿并进入审核。审核通过后点「继续」，依次进入配音、分镜和渲染，每一步都由人工确认。</small>
        </template>
        <small v-else>制作任务需要 aiv 能力已启用并授予全部权限。{{ aiv.issues.length ? '当前能力有缺失项，见「能力管理」。' : '请在「能力管理」中启用并授权。' }}</small>
      </form>
      <div class="list"><div v-for="p in productions" :key="p.production_id">
        <div class="row wrap"><strong>{{ p.title }}</strong>{{ stageTitle(p) }} · {{ pstatus[p.status] || p.status }}
          <span class="spacer"></span><small>{{ date(p.updated_at) }}</small>
          <button v-if="pendingTask(p) && personLoaded('aip.narration')" :disabled="busy" @click="narration(pendingTask(p))">配音审核</button>
          <button v-if="p.status !== 'completed'" class="plain" :disabled="busy" @click="resumeProduction(p.production_id)">继续</button>
        </div>
        <small v-if="pendingTask(p) && !personLoaded('aip.narration')">请在人物能力页加载口播能力。</small>
        <section v-else-if="pendingTask(p) && narrationTask===pendingTask(p)">
          <div class="row wrap"><button class="primary" :disabled="busy" @click="narration(pendingTask(p),'generate')">仅本地生成</button>
            <button :disabled="busy" @click="narration(pendingTask(p),'remote')">允许远程生成</button>
            <small>使用人物当前音色。相同请求会复用待审核候选。</small></div>
          <p v-if="!takes.length">尚无配音，请先配置人物声音和语音服务。</p>
          <div v-for="t in takes" :key="t.candidate_id" class="row wrap">
            <small>{{ date(t.created_at) }} · {{ t.provider_id }} · {{ t.status==='pending'?'待审核':t.status==='accepted'?'已采用':'已退回' }} {{ t.note }}</small>
            <button :disabled="busy" @click="narration(pendingTask(p),'preview',t.candidate_id)">试听</button>
            <audio v-if="playing===t.candidate_id" :src="sound" controls autoplay></audio>
            <template v-if="t.status==='pending'">
              <button :disabled="busy" @click="narration(pendingTask(p),'accept',t.candidate_id)">采用</button>
              <button :disabled="busy" @click="narration(pendingTask(p),'reject',t.candidate_id)">退回</button>
            </template>
          </div>
        </section>
      </div>
        <p v-if="!productions.length">暂无制作记录。{{ aivReady ? '在上方新建制作。' : '安装并启用 aiv 后可在此新建，或在 CLI 中用 aip production create 开始。' }}</p></div>
      <h3>任务</h3>
      <form v-if="articleOp" class="row wrap article" @submit.prevent="createArticle">
        <template v-if="articleOp.ready && personLoaded('aid')">
          <input aria-label="图文标题" v-model="articleTitle" maxlength="200" placeholder="标题，留空用文档一级标题">
          <input hidden ref="articlePick" type="file" multiple accept=".md,.txt,.png,.jpg,.jpeg,.gif,.webp" @change="onArticlePick">
          <button type="button" @click="articlePick?.click()"><Upload/> {{ articleFiles?.length ? `已选 ${articleFiles.length} 个文件` : '选文档和图片' }}</button>
          <button class="primary" :disabled="busy || !articleFiles?.length">新建图文任务</button>
          <small>一篇 .md 或 .txt，可带最多 20 张图。生成的图文包和预览会作为产物出现，等待审核。</small>
        </template>
        <small v-else-if="articleOp.ready && !personLoaded('aid')">aid 还没有加载给这位数字人，到「能力」页打开。</small>
        <small v-else>图文任务需要先在工作区「能力管理」安装并启用 aid。</small>
      </form>
      <div class="list"><button v-for="t in tasks" :key="t.task_id as string" class="row task-row" :aria-current="openTask===t.task_id" @click="openTask = openTask===t.task_id ? '' : (t.task_id as string)"><small>{{ t.title }}</small>{{ state(t.state) }}{{ t.stop_reason ? ' · ' + t.stop_reason : '' }}<span class="spacer"></span><small>{{ (t.task_id as string).slice(-8) }}</small></button>
        <p v-if="!tasks.length">暂无任务。在 CLI 中用 aip task create 开始。</p></div>
      <TaskDetail v-if="openTask" :key="openTask" :person="id" :task="openTask" @busy="busy=$event" @close="openTask=''" @changed="reloadLists" @open="openTask = $event" />
    </section>
  </div>
</template>

<style scoped>
.workshop { border: 1px solid var(--line); border-radius: 18px; background: var(--paper); padding: 28px 32px; margin: 24px auto; max-width: 1000px }
.workshop h2 small { color: var(--green); font-weight: 600 }
.workshop h3 { margin: 22px 0 10px }
.panel { border-top: 1px solid var(--line); padding-top: 8px; margin-top: 12px }
.steps { display: grid; grid-template-columns: repeat(6, minmax(0,1fr)); gap: 10px; margin: 18px 0 }
.steps button { flex-direction: column; gap: 4px; padding: 14px 6px; border-color: transparent; background: #fff }
.steps button[aria-current=true] { border-color: var(--green); box-shadow: 0 0 0 1px var(--green) }
.steps svg { width: 20px; height: 20px; color: var(--green) }
.steps i { width: 20px; height: 20px; border: 2px dashed #b8c7bf; border-radius: 50% }
.steps small { font-weight: 400; color: #456459 }
.pair { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 28px; align-items: start; margin-bottom: 10px }
.stage { background: #fff; border-radius: 14px; min-height: 260px; display: flex; align-items: center; justify-content: center; overflow: hidden }
.stage img, .stage video { max-width: 100%; max-height: 360px }
dl { display: grid; grid-template-columns: auto 1fr; gap: 8px 16px; margin: 14px 0 18px; font-size: 14px }
dt { color: #456459 } dd { margin: 0; overflow-wrap: anywhere }
.prompt { white-space: pre-wrap; max-height: 7em; overflow: auto }
.wrap { flex-wrap: wrap }
.task-row { width: 100%; text-align: left; border: 0; border-bottom: 1px solid var(--line); border-radius: 0; padding: 10px 6px; justify-content: flex-start }
.task-row[aria-current=true] { background: var(--mint) }
.article { margin: 0 0 12px; padding: 12px 14px; border: 1px dashed var(--line); border-radius: 12px }
.article input:not([type=file]) { flex: 1 1 200px; width: auto; min-width: 0 }
.article button { flex: none }
.article small { flex-basis: 100%; color: #456459 }
form.row input:not([type=file]) { flex: 1 1 160px; width: auto; min-width: 120px }
form.row select { width: auto; flex: none }
@media (max-width: 800px) { .steps { grid-template-columns: repeat(3, minmax(0,1fr)) } .pair { grid-template-columns: 1fr } .workshop { padding: 20px } }
</style>
