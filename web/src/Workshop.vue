<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Check, History, Upload, AudioLines, Image, Badge, Film, Save, RefreshCw, CloudUpload, Sparkles } from 'lucide-vue-next'
import { api, date, explain, request, type Detail, type Operation, type Person, type Studio, type TaskDetail as TaskDetailData } from './api'
import TaskDetail from './TaskDetail.vue'

const props = defineProps<{ mediaUpdate?:{id:string};initialTask?:string;identity?:boolean; initial?:string; person: Person; detail: Detail; reload: () => Promise<void> }>()
const emit = defineEmits<{improve:[page:string,id:string,title:string]; media:[];opened:[];busy: [value: boolean];role:[key:string] }>()
const id = props.person.person_id, path = `people/${id}`
const productionLoaded=ref(false)
const data = ref<Studio>(), busy = ref(false), error = ref(''), notice = ref('')
type Role = keyof typeof labels
const role = ref<Role>(props.initial==='image'?'portrait':props.initial==='brand'?'brand':props.initial==='video'?'intro':(props.initial as Role)||'voice'), url = ref(''), productions = ref<Record<string,string>[]>([]), tasks = ref<Record<string,unknown>[]>([])
const provider = ref(''), model = ref(''), voice = ref(''), prompt = ref(''), file = ref<File>(), pick = ref<HTMLInputElement>()
type Source={title?:string;document_id:string;rel_path:string;current_revision:number}
const sources=ref<Source[]>([]), source=ref(''), elapsed=ref(0), rendering=ref(false)
const lessons=computed(()=>ops.value.some(o=>o.operation==='lesson.render' && o.ready && personCaps.value[o.capability]))
function produce(){
  const doc=sources.value.find(d=>d.document_id===source.value)
  if(!doc)return
  run(async()=>{
    rendering.value=true
    elapsed.value=0
    const timer=setInterval(()=>elapsed.value++,1000)
    try{
      const r=await (await request(path+'/tasks/lesson',{document:doc.document_id,revision:doc.current_revision})).json()
      await loadTasks()
      openTask.value=r.task_id
      notice.value=r.state==='ReviewRequired'?'已生成，等待审核。':'请查看任务详情。'
    }finally{clearInterval(timer);rendering.value=false}
  })
}
const note = ref(''), importRole = ref<Role>(role.value), openTask = ref('')
const personCaps = ref<Record<string, boolean>>({}), ops = ref<Operation[]>([]), articleTitle = ref(''), articleFiles = ref<FileList>(), articlePick = ref<HTMLInputElement>()
const articleOp = computed(() => ops.value.find(o => o.operation === 'article.adapt' && o.ready && personLoaded(o.capability)))
const personLoaded = (id: string) => personCaps.value[id] === true
const library=ref<Source[]>([]), selectedDoc=ref<Source>()
type Mode={enabled:boolean;service?:{name:string;provider:string;fingerprint:string}|null}
const mode=ref<Mode>({enabled:false})
function toggleAuto(){
  const enabled=!mode.value.enabled
  const service=mode.value.service
  if(enabled && !window.confirm(`为 ${props.person.display_name} 持续开启 Auto？后续新建口播视频将自动审核原文摘录。组合创作的互动作品审核通过后也会自动制作讲解样片，${service?'把口播稿或最多 600 字的互动讲解稿和音色参数发送给 '+service.name+'（'+service.provider+'）合成配音，可能产生费用，并自动采用录音、制作视频':'缺少语音服务时暂停'}。不自动发布，可随时关闭。`))return
  run(async()=>{
    const saved=await api<Mode>(path+'/production-mode',{enabled,service,interactive:enabled})
    mode.value={enabled:saved.enabled,service}
  })
}
const pipelines = ref<string[]>([]), pipeline = ref(''), prodTitle = ref(''), prodFile = ref<File>(), prodPick = ref<HTMLInputElement>()
const labels = { voice: '声音', portrait: '形象', brand: '品牌名', logo: '标识', intro: '片头', outro: '片尾', presenter:'真人出镜' }
const channel: Record<string,string> = { brand: 'chat', voice: 'tts', portrait: 'image', logo: 'image', intro: 'video', outro: 'video', presenter:'video' }
const accept: Record<Role,string> = { voice: '.wav,.mp3', portrait: '.png,.jpg,.jpeg,.webp', brand: '.txt', logo: '.png', intro: '.mp4', outro: '.mp4', presenter:'.mp4' }
const groups:{name:string;roles:Role[]}[]=[
  {name:'声音',roles:['voice']},{name:'图像',roles:['portrait']},
  {name:'品牌',roles:['brand','logo']},{name:'视频',roles:['intro','outro','presenter']}]
const groupIcons=[AudioLines,Image,Badge,Film]
const tones=['violet','blue','orange','rose']
const saving=ref(false),updating=ref(false)
const wave=ref<number[]>([])
async function getWave(blob:Blob){
  wave.value=[]
  if(blob.size>8*1024*1024 || typeof OfflineAudioContext==='undefined')return
  try{
    const sound=await new OfflineAudioContext(1,1,16000).decodeAudioData(await blob.arrayBuffer())
    const points=sound.getChannelData(0)
    const peaks=Array.from({length:72},(_,k)=>{
      let peak=0
      for(let i=Math.floor(k*points.length/72);i<Math.floor((k+1)*points.length/72);i++)peak=Math.max(peak,Math.abs(points[i]))
      return peak
    })
    const top=Math.max(.001,...peaks)
    wave.value=peaks.map(v=>Math.max(3,Math.round(56*v/top)))
  }catch{ /* Native audio controls remain available. */ }
}
const fileError=ref('')
function chooseFile(selected?:File){
  if(!selected||busy.value)return
  file.value=undefined
  if(pick.value)pick.value.value=''
  fileError.value=''
  clear()
  if(!selected.size){fileError.value='文件为空，请重新选择。';return}
  if(!accept[role.value].split(',').some(ext=>selected.name.toLowerCase().endsWith(ext))){
    fileError.value='支持的格式为 '+accept[role.value];return
  }
  if(selected.size>64*1024*1024){fileError.value='请选择不超过 64 MiB 的文件。';return}
  brandInput.value=''
  file.value=selected
}
const group=computed(()=>groups.find(g=>g.roles.includes(role.value))!)
const sourceMode=ref<'local'|'generate'>('local')
const brandText=ref(''),brandInput=ref('')
function chooseRole(key:Role){updating.value=false;role.value=key;importRole.value=key;emit('role',key);sourceMode.value='local';clear()}
const step = computed(() => data.value?.steps[role.value])
const pending=computed(()=>groups.flatMap(g=>g.roles).filter(k=>{
  const item=data.value?.steps[k]
  return !item?.valid && (k!=='presenter'||!!item?.candidate)
}))
const ready = computed(() => !!data.value && pending.value.length===0)
watch(ready,ok=>{if(!ok)saving.value=false})
type Service=Studio['providers'][number]
function available(p:Service){
  return (p.models[channel[role.value]]||'').split(',').map(m=>m.trim()).filter(m=>m && m!=='import')
}
const options=computed(()=>data.value?.providers.filter(p=>available(p).length && !p.issues?.length)||[])
const choices=computed(()=>options.value.flatMap(service=>
  [...new Set(available(service))].map(name=>({
    key:JSON.stringify([service.id,name]),service,name
  }))
))
type Choice=typeof choices.value[number]
function selectModel(choice?:Choice){
  provider.value=choice?.service.id||''
  model.value=choice?.name||''
  const previous=step.value?.recipe
  const sameService=previous && choice && (choice.service.id===previous.provider || choice.service.provider===previous.provider)
  voice.value=sameService?previous.voice_id||'':''
}
const selectedModel=computed({
  get:()=>JSON.stringify([provider.value,model.value]),
  set:(key:string)=>selectModel(choices.value.find(c=>c.key===key))
})
const loadingModels=ref(false)
const modelsFailed=ref(false)
function refreshModels(preferred=''){
  return run(async()=>{
    if(!data.value)return
    loadingModels.value=true
    modelsFailed.value=false
    try{
      data.value.providers=await api<Studio['providers']>('media-models')
      const prior=step.value?.recipe
      const list=choices.value
      selectModel(list.find(c=>c.service.id===preferred)
        ||list.find(c=>c.key===selectedModel.value)
        ||list.find(c=>c.name===prior?.model && c.service.id===prior.provider)
        ||list.find(c=>c.name===prior?.model && c.service.provider===prior.provider)
        ||list.find(c=>c.service.id===prior?.provider)
        ||list[0])
    }catch(e){
      modelsFailed.value=true
      throw e
    }finally{loadingModels.value=false}
  })
}
watch(()=>props.mediaUpdate,update=>{if(update && sourceMode.value==='generate')refreshModels(update.id)})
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
type ExternalCall={id:string;kind:string;provider:string;state:string;at:string}
const calls=ref<ExternalCall[]>([])
const kinds:Record<string,string>={video:'视频',image:'图片',voice:'配音',speech:'分段配音',voice_candidate:'音色试听',chat:'对话'}
async function refreshCalls(){
  calls.value=await api<ExternalCall[]>(path+'/external-calls')
}
function releaseCall(c:ExternalCall){
  if(!window.confirm('确认已在服务商核实本次请求未执行？误解除可能重复计费。解除后不会自动发起请求。'))return
  run(async()=>{calls.value=await api<ExternalCall[]>(path+'/external-calls/'+c.id+'/release',{confirmed_unfulfilled:true})})
}
async function load() {
  if(props.identity)await refreshCalls()
  data.value = await (await request(`${path}/studio`)).json()
  if(props.identity)return
  ops.value = await (await request('operations')).json()
  personCaps.value = Object.fromEntries(((await (await request(`${path}/capabilities`)).json()) as { id: string; loaded: boolean }[]).map(c => [c.id, c.loaded]))
  if(lessons.value)sources.value=await (await request(path+'/lesson-sources')).json()
  pipelines.value = await (await request(`${path}/production-pipelines`)).json()
  if(pipelines.value.some(p=>p!=='aie:interactive'))mode.value=await api<Mode>(path+'/production-mode')
  if(personLoaded('aip.document') && pipelines.value.some(p=>p!=='aie:interactive')){
    library.value=await api<Source[]>(path+'/documents')
  }
  const oral=pipelines.value.filter(p=>p!=='aie:interactive')
  pipeline.value = oral.length===1 ? oral[0] : pipelines.value.length===1 ? pipelines.value[0] : ''
  await Promise.all([loadProductions(),loadTasks()])
  productionLoaded.value=true
}
async function preview() {
  if (url.value) URL.revokeObjectURL(url.value)
  url.value = ''
  const c = step.value?.candidate
  if (!c) return
  const blob = await (await request(`${path}/studio/${role.value}/preview?candidate=${c}`)).blob()
  if(role.value==='voice')await getWave(blob)
  if(role.value==='brand')brandText.value=await blob.text()
  url.value = URL.createObjectURL(blob)
}
onMounted(() => run(async () => { await load()
  if(props.identity)await preview()
  if(props.initialTask){
    openTask.value=props.initialTask
    emit('opened')
    await nextTick()
    window.scrollTo(0,0)
  } }))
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
  fileError.value=''
  provider.value = model.value = prompt.value = brandInput.value = ''
  file.value = undefined
  if (pick.value) pick.value.value = ''
})

watch([provider, model, importRole], () => { references.value = [] })
function generateCandidate() {
  if(busy.value || modelsFailed.value || !choices.value.some(c=>c.key===selectedModel.value))return
  const selected = importRole.value
  const refs = referenceChoices.value.filter(k => references.value.includes(k))
  if (!window.confirm(`向 ${provider.value} / ${model.value} 发送${labels[selected]}提示词${selected==='voice'?'和音色 ID':''}${refs.length ? '，附带已确认的'+refs.map(k=>labels[k]).join('、'):''}？本次调用可能产生费用。`)) return
  const recipe = { provider: provider.value, model: model.value, prompt: prompt.value,
    voice_id: selected === 'voice' && voice.value ? voice.value : undefined, references: refs }
  run(async () => {
    role.value = selected
    await apply(path + '/studio/generate', {role:selected, recipe, allow_remote:true})
    updating.value=false; notice.value = '已生成' + labels[selected] + '候选，请预览后确认。'
  })
}
function importCandidate() {
  const f=importRole.value==='brand' && brandInput.value.trim()
    ? new File([brandInput.value.trim()],'brand.txt',{type:'text/plain'}) : file.value
  if(!f)return
  run(async () => {
    const form = new FormData()
    const recipe={role:importRole.value,provider:'local',model:'import',prompt:prompt.value.trim()||f.name}
    form.append('recipe',new Blob([JSON.stringify(recipe)],{type:'application/json'}))
    if(importRole.value==='portrait' && /image\/(jpeg|webp)/.test(f.type)){
      const bitmap=await createImageBitmap(f)
      const canvas=document.createElement('canvas')
      canvas.width=bitmap.width;canvas.height=bitmap.height
      canvas.getContext('2d')!.drawImage(bitmap,0,0);bitmap.close()
      const png=await new Promise<Blob|null>(resolve=>canvas.toBlob(resolve,'image/png'))
      if(!png)throw Error('照片无法转换，请上传 PNG')
      form.append('file',png,'portrait.png')
    }else form.append('file',f)
    await apply(`${path}/studio/import`, form)
    role.value = importRole.value; file.value = undefined
    if (pick.value) pick.value.value = ''
    updating.value=false;brandInput.value='';notice.value = `已导入${labels[role.value]}候选，请预览后确认。`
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
const interactive = computed(()=>pipeline.value==='aie:interactive')
watch(pipeline,()=>{
  selectedDoc.value=undefined
  prodFile.value=undefined
  if(prodPick.value) prodPick.value.value=''
})
function downloadHtml(pid:string){
  run(async()=>{
    const blob=await (await request(`${path}/productions/${pid}/export-html`,{})).blob()
    const link=document.createElement('a')
    link.href=URL.createObjectURL(blob)
    link.download='index.html'
    link.click()
    setTimeout(()=>URL.revokeObjectURL(link.href),30000)
    await loadProductions()
  })
}
function createProduction() {
  const f = prodFile.value
  const doc = interactive.value ? undefined : selectedDoc.value
  if (!f && !doc) return
  run(async () => {
    const form = new FormData()
    if (prodTitle.value.trim()) form.append('title', prodTitle.value.trim())
    else if(interactive.value && f) form.append('title',f.name.replace(/\.json$/i,'').slice(0,200))
    form.append('pipeline', pipeline.value)
    if(doc){
      form.append('document',doc.document_id)
      form.append('revision',String(doc.current_revision))
      if(!prodTitle.value.trim()) form.append('title',doc.rel_path.slice(-200))
    }else if(f) form.append('file', f)
    const r = await (await request(`${path}/tasks/production`, form)).json()
    selectedDoc.value=undefined
    prodTitle.value = ''; prodFile.value = undefined
    if (prodPick.value) prodPick.value.value = ''
    await reloadLists()
    const row=productions.value.find(p=>p.production_id===r.production_id)
    openTask.value=r.auto_accepted ? row?.video_task_id||'' : r.task_id
    notice.value=r.auto_accepted ? (row?.video_task_id?'视频已生成，请查看成片。':r.auto_stopped?'自动制作已暂停，请检查制作记录。请勿重复发起付费请求。':'已自动审稿，请查看制作记录并补齐所需素材或语音配置。') : mode.value.enabled&&!interactive.value?'初稿需要你审核。':''
  })
}
function onProductionPick(e: Event) { prodFile.value = (e.target as HTMLInputElement).files?.[0] }
// 继续：推进到下一个人工门，由服务端决定打开哪个任务
type Take = { candidate_id:string; provider_id:string; status:string; created_at:string; note?:string }
type VoicePlan={token:string;voice:string;provider:string;service:string;pending:boolean}
const voicePlan=ref<VoicePlan>(), scriptText=ref(''), voiceIssue=ref('')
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
  const plan=voicePlan.value
  if (allow_remote && (!plan || narrationTask.value!==task || !window.confirm(`允许将上方已审口播稿和音色参数交给 ${plan.provider}（${plan.service}）合成一次配音吗？可能产生费用。`))) return
  if (allow_remote) action = 'generate'
  run(async () => {
    stopPreview()
    if (action === 'preview') {
      sound.value = URL.createObjectURL(await (await request(base + '/' + candidate)).blob())
      playing.value = candidate
      return
    }
    const response = await request(base, action ? {action, candidate, note, allow_remote, token:plan?.token} : undefined)
    const review=await response.json()
    takes.value=review.candidates
    voicePlan.value=review.plan
    scriptText.value=review.script
    voiceIssue.value=review.issue
    narrationTask.value = task
    if(review.advanced){
      await reloadLists()
      openTask.value=productions.value.find(p=>p.production_id===review.advanced)?.video_task_id||''
      notice.value=openTask.value?'视频已生成。':'请查看当前制作进度。'
    }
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
    notice.value = `制作已推进到「${stage(r.production.stage)}」。` + (!r.open_task && r.production.stage==='narration' ? ' 请打开配音审核。' : '')
  })
}
function save() {
  run(async () => { await apply(`${path}/studio/save`, { message: note.value }); note.value = ''; saving.value=false;notice.value = '人物版本已保存，制作时将自动使用。' })
}
function onPick(e: Event) { chooseFile((e.target as HTMLInputElement).files?.[0]) }
const states: Record<string,string> = { Running: '进行中', Paused: '已暂停', NeedsHuman: '待人工处理', ReviewRequired: '待审核', Completed: '已完成', Failed: '失败', Cancelled: '已取消' }
function state(s: unknown) { return states[s as string] || s }
const stages: Record<string,string> = { preview:'互动预览', export:'交付', script: '口播', narration: '配音', storyboard: '分镜', render: '渲染', review: '成片复核', exported: '已导出' }
const pstatus: Record<string,string> = { active: '进行中', paused: '已暂停', completed: '已完成' }
function stage(s: unknown) { return stages[s as string] || s }
</script>

<template>
  <div class="workshop" :class="{materials:identity}">
    <p role="alert" v-if="error">{{ error }}</p><p role="status" v-if="notice">{{ notice }}</p>
    <template v-if="identity">
      <details class="surface" :open="!!calls.length">
        <summary>待核实的外部调用 · {{calls.length}}</summary>
        <button :disabled="busy" @click="run(refreshCalls)">刷新记录</button>
        <article v-for="c in calls" :key="c.id">
          <b>{{kinds[c.kind]||c.kind}} · {{c.provider}}</b> {{date(c.at)}} · {{c.id.slice(-8)}}
          <p v-if="c.state==='submitted'">已取得视频任务编号，使用原参数继续生成时将查询已有任务。</p>
          <template v-else><p>请求进行中或结果未知。请先核对服务商记录，避免重复计费。</p>
          <button :disabled="busy" @click="releaseCall(c)">已核实未执行，解除拦截</button></template>
        </article>
      </details>
    <div class="inner-head">
      <div><div class="inner-title"><h2>人物素材</h2><span v-if="data" class="pill" :class="ready?'ok':'warn'">{{data.confirmed}} / {{data.total}} 项已确认</span></div>
        <p v-if="data && pending.length">还有 {{pending.length}} 项需要完善，选择下方素材继续。</p>
        <p v-else-if="data">素材已确认。保存为人物版本后，制作时会自动使用。</p>
      </div>
      <button v-if="ready" class="primary" :disabled="busy" @click="saving=!saving"><Save/>保存人物版本</button>
    </div>
    <div v-if="data && pending.length" class="missing-assets" aria-label="待完善的素材">
      <button v-for="key in pending" :key="key" :disabled="busy" :aria-pressed="role===key" @click="chooseRole(key)">
        {{labels[key]}} · {{!data.steps[key]?.candidate?'待添加':data.steps[key]?.confirmed?'重新确认':'待确认'}}
      </button>
    </div>
    <form v-if="saving" class="row surface save-form" @submit.prevent="save">
      <input aria-label="版本说明" v-model="note" required maxlength="200" placeholder="这次调整了什么？例如，更换片头">
      <button type="button" :disabled="busy" @click="saving=false">取消</button>
      <button class="primary" :disabled="busy || !ready || !note.trim()">确认保存</button>
    </form>
    <div class="steps">
      <button v-for="(g,i) in groups" :key="g.name" :disabled="busy" :aria-current="g.name===group.name" :aria-label="g.name" @click="chooseRole(g.roles[0])">
        <span class="glyph" :class="tones[i]"><component :is="groupIcons[i]"/></span>
        <span>{{g.name}}<small>{{!g.roles.some(k=>pending.includes(k))?'已确认':'待完善'}}</small></span>
        <Check v-if="g.name===group.name"/>
      </button>
    </div>
    <section v-if="step" class="surface">
      <div class="segments" v-if="group.roles.length>1">
        <button v-for="key in group.roles" :key="key" :disabled="busy" :aria-pressed="role===key" @click="chooseRole(key)">
          <Check v-if="data?.steps[key]?.valid"/>{{labels[key]}}{{key==='presenter'?'（可选）':''}}
        </button>
      </div>
      <div class="pair">
        <div class="stage" :class="'preview-'+role">
          <h2 v-if="url && role==='brand'">{{brandText}}</h2>
          <img v-else-if="url && (role==='portrait'||role==='logo')" :src="url" :alt="labels[role]+'预览'">
          <video v-else-if="url && role!=='voice'" :src="url" controls playsinline></video>
          <template v-else-if="url">
            <div v-if="wave.length" class="wave" aria-hidden="true"><i v-for="(v,i) in wave" :key="i" :style="{height:v+'px'}"></i></div>
            <AudioLines v-else/>
            <audio :src="url" controls aria-label="试听当前声音"></audio>
          </template>
          <p v-else>{{busy?'正在加载…':'暂无'+labels[role]}}</p>
        </div>
        <div class="flow material-info">
          <div class="inner-title"><h2>{{labels[role]}}</h2><span class="pill" :class="step.valid?'ok':'warn'">{{step.candidate ? step.valid?'已确认':step.confirmed?'需要重新确认':'待确认':'待添加'}}</span></div>
          <p v-if="!step.candidate">选择已有文件导入，预览后再确认使用。</p>
          <dl v-if="step.candidate">
            <dt>来源</dt><dd>{{ step.imported ? '本地导入' : '供应商生成' }} · {{ step.recipe?.provider }} / {{ step.recipe?.model }}</dd>
            <dt v-if="step.recipe?.voice_id">音色</dt><dd v-if="step.recipe?.voice_id">{{ step.recipe?.voice_id }}</dd>
            <dt>说明</dt><dd class="prompt">{{ step.recipe?.prompt }}</dd>
            <dt v-if="Object.keys(step.sources ?? {}).length">引用</dt><dd v-if="Object.keys(step.sources ?? {}).length">{{ Object.keys(step.sources ?? {}).map(k => labels[k as keyof typeof labels]).join('、') }}</dd>
          </dl>
          <div class="inner-controls" v-if="step.candidate">
            <button v-if="!step.valid" class="primary" :disabled="busy" @click="confirm">确认使用</button>
            <button :disabled="busy" @click="updating=!updating"><RefreshCw/>{{updating?'收起更新':'更换'+labels[role]}}</button>
          </div>
          <details v-if="data?.history[role]?.length"><summary><History/> 历史候选 · {{data.history[role].length}}</summary>
            <div v-for="c in data.history[role]" :key="c.candidate" class="row"><small>{{ c.candidate.slice(-6) }}</small>{{ c.recipe?.prompt || c.recipe?.model }}<span class="spacer"></span>
              <button :disabled="busy || c.candidate===step.candidate" @click="select(c.candidate)">选回</button>
            </div>
          </details>
        </div>
      </div>
      <div v-if="updating||!step.candidate" class="footline flow">
        <div class="inner-controls">
          <h3>{{step.candidate?'更换':'添加'}}{{labels[role]}}</h3>
          <div class="segments">
            <button :disabled="busy" :aria-pressed="sourceMode==='local'" @click="sourceMode='local'"><Upload/>本地上传</button>
            <button v-if="role!=='brand' && role!=='presenter'" :disabled="busy" :aria-pressed="sourceMode==='generate'" @click="sourceMode='generate';refreshModels()"><Sparkles/>模型生成</button>
          </div>
        </div>
      <form v-if="sourceMode==='local'" @submit.prevent="importCandidate">
        <p>仅保存在本机，请使用本人或已获授权的素材。{{accept[role]}} · 最大 64 MiB</p>
        <p v-if="role==='voice'">真人录音可作为声音样本保存和试听。上传样本不会自动克隆声音。</p>
        <fieldset class="upload-grid" :disabled="busy">
          <input v-if="role==='brand'" v-model="brandInput" @input="file=undefined;fileError=''" maxlength="40" aria-label="品牌名称" placeholder="输入品牌名或选择文本文件">
          <input hidden ref="pick" type="file" :accept="accept[role]" @change="onPick">
          <button type="button" class="drop" @dragover.prevent @drop.prevent="chooseFile($event.dataTransfer?.files[0])" @click="pick?.click()"><CloudUpload/>{{file?.name||'选择文件或拖到这里'}}</button>
          <p v-if="fileError" role="alert" style="width:100%">{{fileError}}</p>
          <input aria-label="来源说明" v-model="prompt" maxlength="2000" placeholder="来源说明（可选）">
          <button class="primary" :disabled="!file && !(role==='brand'&&brandInput.trim())">导入候选</button>
        </fieldset>
      </form>
      <form v-else @submit.prevent="generateCandidate">
        <p v-if="loadingModels" role="status">正在读取可用模型…</p>
        <div v-else-if="modelsFailed || !choices.length" class="inner-controls">
          <p v-if="modelsFailed">模型列表读取失败，请重试。</p>
          <template v-else>
            <p>暂无可生成{{labels[role]}}的模型。</p>
            <button type="button" class="primary" :disabled="busy" @click="emit('media')">去全局设置添加模型</button>
          </template>
          <button type="button" class="plain" :disabled="busy" @click="refreshModels()"><RefreshCw/>重新加载</button>
        </div>
        <fieldset v-else class="generation" :disabled="busy">
          <label class="wide">生成模型
            <select v-model="selectedModel" required aria-label="生成模型">
              <option v-for="c in choices" :key="c.key" :value="c.key">{{c.name}} · {{c.service.id}}</option>
            </select>
          </label>
          <small v-if="role==='voice'" class="wide">{{voice?'沿用当前音色':'使用默认音色'}}</small>
          <label class="wide">{{role==='voice'?'朗读内容':'生成提示词'}}<textarea v-model="prompt" required rows="3" maxlength="2000" :placeholder="role==='voice'?'输入要朗读的文本':'描述想要的画面和风格'"></textarea></label>
          <div class="row wide">
            <label v-for="k in referenceChoices" :key="k"><input type="checkbox" v-model="references" :value="k">参考{{labels[k]}}</label>
            <button class="primary" :disabled="!model || !prompt.trim()">生成候选</button>
          </div>
        </fieldset>
      </form>
      </div>
    </section>
    </template>
    <section v-else class="production">
      <p v-if="!productionLoaded && busy" role="status">正在读取制作资料和任务…</p>
      <div v-if="productionLoaded" v-show="!openTask">

      <p v-if="productionLoaded && !pipelines.some(p=>p!=='aie:interactive')">暂无可用的口播视频流程。请在扩展管理中检查 AIV 是否已启用并授权给当前数字人。</p>
      <section v-if="lessons" class="box">
        <p v-if="data?.saved">使用 {{person.display_name}} 已保存的声音、形象、品牌、标识和片头片尾。</p>
        <p v-else>需要使用数字人的声音和形象时，请先在「基础完善 → 素材」保存人物版本。</p>
        <h3>重制已有视频与图文</h3>
        <p>仅列出已关联原声和视频的母稿。沿用原画面和录音，重新合成品牌片头、片尾并导出 PDF 和字幕。重新制作会保留旧任务，成片需人工审核。</p>
        <label>母稿<select aria-label="母稿" v-model="source" :disabled="busy"><option value="">选择知识库文档</option><option v-for="d in sources" :key="d.document_id" :value="d.document_id">{{d.title||d.rel_path}} · v{{d.current_revision}}</option></select></label>
        <button class="primary" :disabled="busy||!source||!data?.saved" @click="produce">重制图文和视频</button>
        <p v-if="rendering" role="status"><progress/> 本地制作中 · {{elapsed}} 秒</p>
      </section>
      <template v-if="pipelines.length || productions.length"><h3 v-if="pipelines.length">{{ interactive ? '制作互动作品' : pipeline ? '制作口播视频' : '新建作品' }}</h3>
      <section v-if="pipelines.some(p=>p!=='aie:interactive') && !interactive" class="box">
        <button type="button" role="switch" :aria-checked="mode.enabled" :class="{primary:mode.enabled}" :disabled="busy" @click="toggleAuto">Auto · {{mode.enabled?'已开启':'已关闭'}}</button>
        <small> 对 {{person.display_name}} 持续生效。自动审稿、配音、生成视频，{{mode.service?mode.service.name+' 配音可能计费':'缺少语音服务时暂停'}}，不自动发布。</small>
      </section>
      <form v-if="pipelines.length" class="row wrap article" @submit.prevent="createProduction">
        <select v-if="pipelines.length > 1" aria-label="制作类型" :disabled="busy" v-model="pipeline">
          <option disabled value="">选择作品类型</option>
          <option v-for="name in pipelines" :key="name" :value="name">{{ name==='aie:interactive' ? '互动作品 · AIE' : '口播视频 · '+name }}</option>
        </select>
          <input aria-label="制作标题" v-model="prodTitle" maxlength="200" placeholder="作品标题（可选）">
          <label v-if="pipeline && !interactive && library.length">来源文档
            <select v-model="selectedDoc" :disabled="busy" @change="prodFile=undefined; if(prodPick) prodPick.value=''">
              <option :value="undefined">上传本地文件</option>
              <option v-for="d in library" :key="d.document_id" :value="d">{{d.rel_path}} · v{{d.current_revision}}</option>
            </select>
          </label>
          <input hidden ref="prodPick" type="file" :accept="interactive?'.json':'.md,.txt'" @change="onProductionPick" >
          <button v-if="!selectedDoc" type="button" :disabled="busy || !pipeline" @click="prodPick?.click()"><Upload/> {{ prodFile ? prodFile.name : interactive ? '选择作品 JSON' : '选择来源文档' }}</button>
          <button class="primary" :disabled="busy || !pipeline || (!prodFile && !selectedDoc)">{{ interactive ? '生成互动预览' : mode.enabled ? (busy?'制作中…':'制作视频') : '生成口播初稿' }}</button>
          <small v-if="interactive">上传 AIE 作品 JSON，在预览中试用并审核。通过后生成离线 HTML，无需配音或人物素材。</small>
          <small v-else-if="pipeline && !mode.enabled">从文档提取口播初稿，审核后再配音、制作分镜和视频。无需提供旧视频。</small>
      </form>
      <h3>制作记录</h3>
      <div class="list"><div v-for="p in productions" :key="p.production_id">
        <div class="row wrap"><strong>{{ p.title }}</strong>{{ stage(p.stage) }} · {{ pstatus[p.status] || p.status }}
          <span class="spacer"></span><small>{{ date(p.updated_at) }}</small>
          <button v-if="p.stage==='narration' && personLoaded('aip.narration')" :disabled="busy" @click="narration(p.script_task_id)">配音审核</button>
          <button v-if="p.video_task_id" class="primary" :disabled="busy" @click="openTask=p.video_task_id">查看成片</button>
          <button v-else-if="p.delivery_task_id" :disabled="busy" @click="downloadHtml(p.production_id)">下载离线 HTML</button>
          <button v-else-if="p.status !== 'completed'" class="plain" :disabled="busy || !!p.provider_error" @click="resumeProduction(p.production_id)">{{p.capability==='aie' ? (p.stage==='export'?'生成交付文件':'查看预览') : '继续'}}</button>
        </div>
        <small v-if="p.provider_error && p.status !== 'completed'" role="alert">{{ p.provider_error }}</small>
        <small v-else-if="p.stage==='narration' && !personLoaded('aip.narration')">请在人物能力页加载口播能力。</small>
        <section v-else-if="p.stage==='narration' && narrationTask===p.script_task_id">
          <details open>
            <summary>已审口播稿 · {{ Array.from(scriptText.trim()).length }} 字</summary>
            <p style="white-space:pre-wrap;line-height:1.8;max-height:14em;overflow:auto">{{ scriptText }}</p>
          </details>
          <p v-if="voiceIssue" role="status">{{ voiceIssue }}</p>
          <div v-else-if="voicePlan" class="row wrap">
            <span>{{ person.display_name }} · {{ voicePlan.voice }} · {{ voicePlan.provider }}</span>
            <small v-if="voicePlan.pending">已有相同稿件和音色的配音，请先试听。退回后可重新生成。</small>
            <button v-else-if="!takes.some(t=>t.status==='accepted')" class="primary" :disabled="busy" @click="narration(p.script_task_id,'remote')">使用人物音色生成配音</button>
          </div>
          <div v-for="t in takes" :key="t.candidate_id" class="row wrap">
            <small>{{ date(t.created_at) }} · {{ t.provider_id }} · {{ t.status==='pending'?'待审核':t.status==='accepted'?'已采用':'已退回' }} {{ t.note }}</small>
            <button :disabled="busy" @click="narration(p.script_task_id,'preview',t.candidate_id)">试听</button>
            <audio v-if="playing===t.candidate_id" :src="sound" controls autoplay></audio>
            <template v-if="t.status==='pending'">
              <button :disabled="busy" @click="narration(p.script_task_id,'accept',t.candidate_id)">采用</button>
              <button :disabled="busy" @click="narration(p.script_task_id,'reject',t.candidate_id)">退回</button>
            </template>
          </div>
        </section>
      </div>
        <p v-if="!productions.length">暂无制作记录。{{ pipelines.length ? '在上方新建制作。' : '请为当前人物加载已启用并授权的制作能力。' }}</p></div>
      </template>
      <h3>任务与历史成果</h3>
      <form v-if="articleOp" class="row wrap article" @submit.prevent="createArticle">
          <input aria-label="图文标题" v-model="articleTitle" maxlength="200" placeholder="标题，留空用文档一级标题">
          <input hidden ref="articlePick" type="file" multiple accept=".md,.txt,.png,.jpg,.jpeg,.gif,.webp" @change="onArticlePick">
          <button type="button" @click="articlePick?.click()"><Upload/> {{ articleFiles?.length ? `已选 ${articleFiles.length} 个文件` : '选文档和图片' }}</button>
          <button class="primary" :disabled="busy || !articleFiles?.length">新建图文任务</button>
          <small>一篇 .md 或 .txt，可带最多 20 张图。生成的图文包和预览会作为产物出现，等待审核。</small>
      </form>
      <div class="list"><button v-for="t in tasks" :key="t.task_id as string" class="row task-row" :aria-current="openTask===t.task_id" @click="openTask = openTask===t.task_id ? '' : (t.task_id as string)"><small>{{ t.title }}</small>{{state(t.state)}}<span class="spacer"></span><small>{{ (t.task_id as string).slice(-8) }}</small></button>
        <p v-if="!tasks.length">暂无任务。可在此创建图文任务，或前往「工作台」安排工作。</p></div>
      </div>
      <div id="open-review"></div>
      <TaskDetail @improve="(page,id,title)=>emit('improve',page,id,title)" v-if="openTask" :key="openTask" :person="id" :task="openTask" @busy="busy=$event" @close="openTask=''" @changed="reloadLists" @open="openTask = $event" />
    </section>
  </div>
</template>

<style scoped>
.workshop { border: 1px solid var(--line); border-radius: 18px; background: var(--paper); padding: 28px 32px; margin: 24px auto; max-width: 1000px }
.workshop h2 small { color: var(--green); font-weight: 600 }
.workshop h3 { margin: 22px 0 10px }
.panel { border-top: 1px solid var(--line); padding-top: 8px; margin-top: 12px }
.steps { display: grid; grid-template-columns: repeat(4, minmax(0,1fr)); gap: 10px; margin: 18px 0 }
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
@media (max-width: 800px) { .steps { grid-template-columns: repeat(2, minmax(0,1fr)) } .pair { grid-template-columns: 1fr } .workshop { padding: 20px } }
.materials{padding:0;max-width:none;border:none;background:none;margin:0}
.materials h3{margin:0}
.materials .steps{gap:14px}
.materials .steps button{flex-direction:row;gap:12px;justify-content:start;text-align:left;padding:16px;border:1px solid var(--line);border-radius:14px;font-size:16px}
.materials .steps button[aria-current=true]{border-color:#25846c;background:#f5fffb;box-shadow:inset 0 0 0 1px #25846c}
.materials .steps button>svg{margin-left:auto}
.materials .steps .glyph svg{color:inherit}
.materials .steps small{font-size:12px;color:var(--muted)}
.materials .stage{min-height:230px;background:#f0f5f4}
.materials .preview-portrait,.materials .preview-logo{background:radial-gradient(#cbdad5 1px, transparent 1px) center / 12px 12px,#f3f7f6}
.materials .preview-voice{flex-direction:column;gap:24px;background:linear-gradient(130deg,#e5f5f0,#ebebfb);padding:24px}
.preview-voice audio{width:min(100%,410px)}
.wave{display:flex;align-items:center;justify-content:center;gap:3px;width:94%;height:60px}
.wave i{height:8px;width:4px;background:#477c86;border-radius:4px}
.materials .preview-brand{background:#183d36;color:#fff;letter-spacing:.05em;padding:20px}
.materials .preview-brand h2{font-size:32px;overflow-wrap:anywhere}
.materials .pair{align-items:center;margin:0;gap:32px}
.materials .segments+.pair{margin-top:20px}
.materials dl{margin:4px 0;grid-template-columns:auto minmax(0,1fr);gap:12px 24px}
.materials .material-info{overflow-wrap:anywhere}
.materials fieldset{padding:0;margin:12px 0;border:0;min-width:0;width:100%}
.materials fieldset select,.materials fieldset input{max-width:100%;width:auto;flex:1 1 150px}
.materials fieldset input[type=checkbox]{flex:none}
.materials summary svg{vertical-align:middle}
.materials .upload-grid{display:flex;flex-wrap:wrap;gap:12px}
.drop{width:100%;border:dashed 1px #82b8a8;border-radius:12px;background:#f4faf7;color:var(--green);padding:25px;overflow-wrap:anywhere}
.save-form input{flex:1 1 220px}
@media(max-width:800px){.materials .steps{gap:8px}.materials .steps button{padding:10px;gap:8px;font-size:14px}.materials .pair{gap:16px;grid-template-columns:minmax(0,1fr)}.materials .stage{min-height:170px}.materials .stage img{max-height:250px}}
@media(max-width:380px){
  .materials .steps .glyph{width:30px;height:32px}
  .materials .steps button>svg{display:none}
}
.generation{display:grid;gap:14px;grid-template-columns:repeat(auto-fit,minmax(min(220px,100%),1fr))}
.generation .wide{grid-column:1/-1}
.materials .generation :is(select,input:not([type=checkbox])){width:100%}
.production{overflow-wrap:anywhere;min-width:0}
.production h2{font-size:20px;margin:0 0 8px}
.production .box{display:grid;gap:12px;margin-top:18px;background:#eef7f3;padding:18px;border-radius:14px;grid-template-columns:minmax(0,1fr)}
.production .box h3{margin:0;font-size:16px}
.production .box select,.production form.row select{max-width:100%;text-overflow:ellipsis}
.production .box button{justify-self:start}
.production :is(p,small){line-height:1.65}
.production .task-row{flex-wrap:wrap}
.production button{max-width:100%;overflow-wrap:anywhere}
</style>
