<script setup lang="ts">
import ContentView from './ContentView.vue'
import { PenLine, Eye, NotebookPen, RotateCcw, CircleCheck, History as HistoryIcon, Archive, UserRoundPen } from 'lucide-vue-next'
import PersonDetails from './PersonDetails.vue'
import { computed, nextTick, onMounted, onBeforeUnmount, watch, ref } from 'vue'
import { ArrowDown, Search, Copy, ArrowUp, Sprout, BookUser, Download, GitBranch, History, Images, Plus, Upload, Blocks, Layers } from 'lucide-vue-next'
import { api, date, explain, portrait, request, stream, type Detail, type Home, type Message, type Person } from './api'
import Versions from './Versions.vue'
import { reactive } from 'vue'
import { assignmentDraft,hasAssignment } from './work'
import ThreadTask from './TaskDetail.vue'
import ConversationWork from './ConversationWork.vue'
import WorkDesk from './WorkDesk.vue'
import Work from './Work.vue'
import Code from './Code.vue'
import mark from '../art/mark.svg'
import { Inbox, ChevronsUpDown, ChevronRight, Puzzle, SlidersHorizontal, Menu, X, Settings2 } from 'lucide-vue-next'
import Growth from './Growth.vue'
import Workshop from './Workshop.vue'
import PersonCapabilities from './PersonCapabilities.vue'
import Overview from './Overview.vue'
import { render } from './render'

const props = defineProps<{ setupPerson?:boolean; mediaUpdate?:{id:string}; startChat?:string; home: Home; person: Person; reload: () => Promise<void> }>()
const emit = defineEmits<{ library:[];extensions:[]; busy: [value: boolean]; media: []; models: [] }>()
const id = props.person.person_id, path = `people/${id}`
const names:Record<string,string>={'工作台':'工作台','记录':'工作记录','目标':'工作目标','制作':'制作作品','成长':'学习和记忆'}
const inputBox=ref<HTMLTextAreaElement>()
const projects=ref<HTMLDialogElement>()
const showFiles=ref(false)
const optionsPanel=ref<HTMLDetailsElement>()
const learningDraft=reactive({goal:'',name:'',content:''})
function learnFrom(text:string,asSkill:boolean){
  const key=asSkill?'goal':'content'
  if(learningDraft[key] && !confirm('替换尚未提交的学习草稿？'))return
  const limit=asSkill?500:2000
  if(text.length>limit && !confirm('内容较长，将取前 '+limit+' 字作为草稿，之后可以编辑。继续吗？'))return
  learningDraft[key]=text.slice(0,limit)
  learningPanel.value=asSkill?'growth':'memories'
  navigate('成长')
}
function planFrom(index:number){
  const text=messages.value[index].content
  const question=messages.value[index-1]?.content||''
  if(hasAssignment(assignment)&&!confirm('替换当前工作草稿？'))return
  if((text.length>14000||question.length>1000)&&!confirm('内容较长，将截取目标前 1,000 字和回复前 14,000 字，可在确认前编辑。继续吗？'))return
  Object.assign(assignment,assignmentDraft(model.value==='mock'?props.home.models[0]?.id:model.value),{origin:[cid.value,messages.value[index].seq],objective:question.slice(0,1000),source:text.slice(0,14000)})
  openCard('目标','new')
}
function viewProjects(){
  showFiles.value=true
  projects.value?.showModal()
}
function conversation(next=''){
  drawer.value?.close()
  navigate('工作台')
  if(next && next===cid.value)return
  run(async()=>{await switchChat(next);await nextTick();inputBox.value?.focus()})
}
const settings=[['构成','人物概览',Layers],['人格','人格',BookUser],['素材','素材',Images],['能力','能力',Blocks],['版本','版本',GitBranch]] as const
const isSetup=computed(()=>settings.some(([key])=>tab.value===key))
const locationTitle=computed(()=>settings.find(([key])=>key===tab.value)?.[1]||names[tab.value])
const drawer=ref<HTMLDialogElement>()
const mobile=ref(window.matchMedia('(max-width: 820px)').matches)
const narrow=window.matchMedia('(max-width: 820px)')
function resize(){drawer.value?.close();mobile.value=narrow.matches}
onMounted(()=>narrow.addEventListener('change',resize))
onBeforeUnmount(()=>narrow.removeEventListener('change',resize))
const learningPanel=ref<'documents'|'memories'|'growth'>('documents')
const threadDialog=ref<HTMLDialogElement>(),threadTask=ref(''),traceVersion=ref(0)
function openThread(page:string,key:string){
  if(page!=='记录'){openCard(page,key);return}
  threadTask.value=key
  threadDialog.value?.showModal()
}
function closeThread(){
  threadTask.value=''
  traceVersion.value++
  void props.reload().catch(e=>error.value=explain(e))
}
function threadBusy(value:boolean){busy.value=value;emit('busy',value)}
const deskTask=ref(''),goalId=ref(''),returnTitle=ref('')
function improve(page:string,id:string,title:string){
  deskTask.value=id
  returnTitle.value=title||'任务详情'
  if(page==='documents'||page==='memories'||page==='growth'){
    learningPanel.value=page
    navigate('成长')
  }else navigate(page)
  window.scrollTo(0,0)
}
function navigate(name:string){
  if(name==='记录' && !returnTitle.value)deskTask.value=''
  if(name==='记录'||name==='工作台')returnTitle.value=''
  if(optionsPanel.value)optionsPanel.value.open=false

  drawer.value?.close()
  window.scrollTo(0,0)
  tab.value=name
  clear()
  if(name==='工作台'){scroll();void props.reload().catch(e=>error.value=explain(e))}
}
const initialRole=ref('')
const reviewTask=ref('')
function openCard(name:string,key?:string){
  if(name==='工作')name='工作台'
  if(name==='记录'&&key){navigate(name);deskTask.value=key;return}
  if(name==='目标')goalId.value=key||''
  if(name==='素材')initialRole.value=key||''
  if(name==='制作')reviewTask.value=key||''
  navigate(name)
}
const tab = ref(props.setupPerson?'构成':'工作台'), detail = ref<Detail>(), busy = ref(false), error = ref(''), notice = ref('')
const sessions = computed(() => props.home.sessions.filter(s => s.person_id === id))
const cid = ref(''), model = ref(''), persona = ref(''), note = ref('')
// Unsent text stays local to this mounted person's workspace.
const drafts=reactive(new Map<string,string>())
const draft=computed({
  get:()=>drafts.get(cid.value)||'',
  set:(value:string)=>{if(value)drafts.set(cid.value,value);else drafts.delete(cid.value)}
})
const newModel=ref(''), historyQuery=ref('')
const shownSessions=computed(()=>{
  const q=historyQuery.value.trim().toLowerCase()
  return sessions.value.filter(s=>!q || [s.title,date(s.updated_at),drafts.get(s.conversation_id)].join(' ').toLowerCase().includes(q))
})
const copied=ref(-1)
let copiedTimer:number
onBeforeUnmount(()=>window.clearTimeout(copiedTimer))
async function copyReply(index:number,text:string){
  try{
    await navigator.clipboard.writeText(text)
    copied.value=index
    window.clearTimeout(copiedTimer)
    copiedTimer=window.setTimeout(()=>copied.value=-1,1800)
  }catch{error.value='浏览器未允许复制，请选中文字手动复制。'}
}
const messages = ref<Message[]>([]), log = ref<HTMLElement>(), upload = ref<HTMLInputElement>()
const editingBase = ref<string | null>(null)
const unbound=computed(()=>!!cid.value && sessions.value.find(s=>s.conversation_id===cid.value)?.model_profile==='')
const modelKnown = computed(() => model.value === 'mock' || props.home.models.some(m => m.id === model.value))
const kinds: Record<string,string> = { voice: '声音', image: '图片', video: '视频' }
const image = computed(()=>props.person.avatar || portrait(props.person.display_name))
const previewPersona=ref(false)
const changed=computed(()=>persona.value!==(detail.value?.persona??''))
const writing=ref<HTMLTextAreaElement>()
function editDraft(){
  previewPersona.value=false
  nextTick(()=>{
    if(!writing.value)return
    writing.value.focus()
    writing.value.setSelectionRange(persona.value.length,persona.value.length)
    writing.value.scrollTop=writing.value.scrollHeight
  })
}
function discardDraft(){
  if(!confirm('放弃这次未发布的修改？'))return
  persona.value=detail.value?.persona??''
  editingBase.value=detail.value?.base??null
}
const profession=ref(''),audience=ref(''),mission=ref('')
const assignment=reactive(assignmentDraft(props.home.models[0]?.id))
const shortcuts=computed(()=>{
  const w=props.person.work
  return w?[{key:'待审核',n:w.review},{key:'已退回',n:w.returned},{key:'待确认',n:w.planned},{key:'需处理',n:w.attention},{key:'进行中',n:w.running}].filter(i=>i.n):[]
})
function openQueue(key:string){
  Object.assign(inbox,{filter:key,query:'',limit:8})
  navigate('记录')
}
function continueInvestigation(question:string,terms:string[]){
  if(draft.value.trim()){error.value='请先处理输入框里的草稿。';return}
  draft.value='请继续核对以下问题，优先补查上次没有找到的线索。请说明证据和仍无法验证的部分。\n'+question+'\n待查词：'+terms.join('、')
  nextTick(()=>inputBox.value?.focus())
}
function discussGap(report:string){
  if(draft.value.trim()){error.value='请先处理输入框里的草稿。';return}
  draft.value=`请保留原目标，比较补充能力与调整方案的代价和局限。先讨论，不创建任务。以下是此前的缺口说明。\n${report}`
  nextTick(()=>inputBox.value?.focus())
}
function reviseInChat(task:string,title:string,note:string){
  const text='请修改「'+title+'」（任务 '+task+'），保留原版本。修改意见如下。\n'+note
  if(!draft.value.includes(text)){
    const next=[draft.value,text].filter(Boolean).join('\n\n')
    if(next.length>16000){error.value='草稿过长，请先精简内容。';return}
    draft.value=next
  }
  nextTick(()=>inputBox.value?.focus())
}
function refreshOnReturn(){
  if(!document.hidden && !busy.value)void props.reload().catch(e=>error.value=explain(e))
}
onMounted(()=>document.addEventListener('visibilitychange',refreshOnReturn))
onBeforeUnmount(()=>document.removeEventListener('visibilitychange',refreshOnReturn))
const inbox=reactive({filter:'全部',query:'',limit:8})
const hasDraft=computed(()=>!!(drafts.size||learningDraft.goal||learningDraft.name||learningDraft.content||hasAssignment(assignment)||changed.value||profession.value||audience.value||mission.value))
function beforeLeave(event:BeforeUnloadEvent){
  event.preventDefault()
  event.returnValue=true
}
watch(hasDraft,dirty=>{
  if(dirty)window.addEventListener('beforeunload',beforeLeave)
  else window.removeEventListener('beforeunload',beforeLeave)
})
onBeforeUnmount(()=>window.removeEventListener('beforeunload',beforeLeave))
defineExpose({hasDraft})
function addRole(){
  const block=['# 职业与工作目标','我是一名'+profession.value+'。','我的服务对象是'+audience.value+'。','我的工作目标是'+mission.value+'。'].join('\n')
  const updated=persona.value.trim()+'\n\n'+block
  if(updated.length>32000){error.value='人格内容过长，请先精简。';return}
  persona.value=updated.trim(); editDraft(); profession.value='';audience.value='';mission.value=''
}
const profile = ref({name:'',bio:'',state:'active',gender:'',birth_month:'',age:''})
const selected = ref(''), difference = ref('')
function saveProfile() {
  run(async()=>{
    await api(path+'/profile',{...profile.value,base:detail.value!.person})
    await refresh()
    await props.reload()
    notice.value='人物资料已保存。'
  })
}
function compareRevision(rid:string) {
  run(async()=>{
    const result=await api<{diff:string}>(path+'/persona/'+rid+'/diff')
    selected.value=rid
    difference.value=result.diff
  })
}
function restoreRevision() {
  if (!confirm('将所选历史人格发布为新修订，保留当前修订。继续吗？')) return
  run(async()=>{
    await api(path+'/persona/'+selected.value+'/restore',{base:detail.value!.base})
    await refresh(true)
    notice.value='已恢复为新修订。请在版本页保存人物快照。'
  })
}
function clear() { error.value = ''; notice.value = '' }
async function run(fn: () => Promise<void>) {
  if (busy.value) return
  clear(); busy.value = true; emit('busy', true)
  try { await fn() } catch(e) { error.value = explain(e) }
  finally { busy.value = false; emit('busy', false) }
}
async function refresh(reset = false) {
  const current = await api<Detail>(path)
  if (reset || persona.value === (detail.value?.persona ?? '')) {
    persona.value = current.persona ?? ''
    if(reset)previewPersona.value=!!current.base
    editingBase.value = current.base
  }
  selected.value=''
  profile.value={gender:current.person.gender??'',birth_month:current.person.birth_month??'',age:current.person.birth_month?'':String(current.person.age??''),name:current.person.display_name,bio:current.person.bio,state:current.person.lifecycle_state}
  detail.value = current
}
const follow=ref(true)
function onScroll(){
  const el=log.value
  if(el && el.clientHeight)follow.value=el.scrollHeight-el.clientHeight-el.scrollTop<60
}
function scroll(force=false) {
  if(force)follow.value=true
  nextTick(()=>{if(log.value && follow.value)log.value.scrollTop=log.value.scrollHeight})
}
function sizeInput(){
  const el=inputBox.value
  if(!el)return
  el.style.height='auto'
  el.style.height=Math.min(el.scrollHeight,window.innerHeight*0.28)+'px'
}
watch([draft,tab,mobile],()=>nextTick(sizeInput))
async function switchChat(next = '') {
  if(!cid.value)newModel.value=model.value
  const session = sessions.value.find(s => s.conversation_id === next)
  const rows = next ? await api<Message[]>(`${path}/messages/${next}`) : []
  cid.value = next
  model.value=session ? session.model_profile : newModel.value || detail.value?.model || props.home.models[0]?.id || 'mock'
  copied.value=-1
  messages.value = rows; scroll(true)
}
onMounted(() => run(async () => { await refresh(true); await switchChat(props.startChat) }))
function reviewCheck(task:string,title:string,revision:number,sha256:string){
  if(!modelKnown.value||busy.value||model.value==='mock'){error.value='请使用已配置对话模型的原会话自检。';return}
  if(!confirm(`将「${title}」第 ${revision} 版待审正文、相关能力说明和对话上下文发送给 ${model.value} 自检，可能产生费用。不会执行工具或通过审核。继续吗？`))return
  send({task,revision,sha256},title)
}
function prototype(seq?:number){
  if(seq==null||busy.value)return
  if(!modelKnown.value||model.value==='mock'){error.value='请在已配置对话模型的会话中开发原型。';return}
  if(confirm(`将缺口说明和对话上下文发送给 ${model.value}，可能产生费用。允许在独立项目创建 Python 原型及测试文件，并检查语法。不会运行代码或安装扩展。继续吗？`))send(undefined,undefined,seq)
}
type VideoSource={document_id:string;current_revision:number;rel_path:string}
const videoDocs=ref<VideoSource[]>([]),videoDoc=ref<VideoSource>(), videoFlows=ref<string[]>([]), videoFlow=ref(''),videoMode=ref(false),videoAuto=ref(false)
watch(cid,()=>{videoMode.value=false;videoDoc.value=undefined})
function chooseVideo(){
  if(videoMode.value){videoMode.value=false;return}
  run(async()=>{
    const flows=(await api<string[]>(path+'/production-pipelines')).filter(f=>f!=='aie:interactive')
    if(!flows.length)throw new Error('请在人物能力中加载口播视频扩展。')
    videoFlows.value=flows
    videoFlow.value=flows.length===1?flows[0]:''
    videoDocs.value=await api<VideoSource[]>(path+'/documents')
    if(!videoDocs.value.length)throw new Error('请先在学习和记忆中添加文档。')
    videoAuto.value=(await api<{enabled:boolean}>(path+'/production-mode')).enabled
    videoDoc.value=undefined
    videoMode.value=true
  })
}
function send(check?:{task:string;revision:number;sha256:string},title?:string,gap_seq?:number) {
  const doc=!check && gap_seq==null && videoMode.value ? videoDoc.value : undefined
  if(videoMode.value && !check && gap_seq==null && (!doc||!videoFlow.value))return
  const video=doc?{document:doc.document_id,revision:doc.current_revision,pipeline:videoFlow.value,auto:videoAuto.value}:undefined
  const message = doc?`把《${doc.rel_path}》第 ${doc.current_revision} 版制作成口播视频。`:gap_seq!=null?`请针对第 ${gap_seq} 条消息的能力缺口开发独立原型和测试文件，仅检查语法。`:check?`请对照原始需求自检「${title}」第 ${check.revision} 版（任务 ${check.task}），说明依据和无法验证的部分。`:draft.value.trim()
  if (!message || !modelKnown.value) return
  run(async () => {
    const before = messages.value
    messages.value = [...before, {role:'user',content:message}, {role:'assistant',content:''}]
    if(!cid.value)newModel.value=model.value
    if(!check&&gap_seq==null&&!doc)draft.value = ''
    scroll(true)
    try {
      await stream(`${path}/chat`, { conversation:cid.value || null, model:model.value, message, check, gap_seq, video }, (conversation, reply) => {
        if(conversation)cid.value = conversation
        const pending=reply.trimStart()
        messages.value[messages.value.length - 1].content = pending.startsWith('{') && pending.includes('"production.compose"') ? '正在撰写文章并准备视频…' : pending.startsWith('{') && pending.includes('"production.create"') ? '正在核对来源文章和制作进度…' : reply
        scroll()
      })
      if(doc)videoMode.value=false
      // Read back the persisted turn, including only tools the server actually ran.
      if(cid.value){
        try{
          messages.value=await api<Message[]>(path+'/messages/'+cid.value)
          scroll()
        }catch{notice.value='已收到回复，操作记录暂时无法刷新。'}
      }
    } catch(e) {
      messages.value = before
      if(!check&&gap_seq==null&&!doc)draft.value = message
      if (cid.value) messages.value = await api<Message[]>(`${path}/messages/${cid.value}`)
      throw e
    } finally { await props.reload() }
  })
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); send() }
}
const template = `我是（名字），（一句话：做什么、教谁、和谁一起）。

# Identity
我面向（受众），只谈（范围）。
我不做（边界），而是（替代做法）。

# Tone
说话（风格）。先（习惯），再（习惯）。
每次回答（长度或形式上的约束）。

# Stance
对方出错时我（态度）。
没把握的事我（原则）。
`
function fillTemplate() { if (!persona.value.trim() || confirm('用模板替换当前内容？')) { persona.value = template; editDraft() } }
function publish() {
  run(async () => {
    await api(`${path}/persona`, { content:persona.value, base:editingBase.value })
    await refresh(true); await props.reload(); notice.value = '已发布。下一轮对话使用新的人格。'
  })
}
function commit() {
  run(async () => {
    await api(`${path}/commits`, { message:note.value })
    note.value = ''; await refresh(); notice.value = '已保存版本。'
  })
}
function addAsset() {
  const file = upload.value?.files?.[0]
  if (!file) return
  upload.value!.value = ''
  run(async () => {
    const ext = file.name.split('.').pop()!.toLowerCase()
    const result = await api<{registered:boolean}>(`${path}/assets/${encodeURIComponent(ext)}?name=${encodeURIComponent(file.name)}`, file)
    await refresh(); notice.value = result.registered ? '已存入本机工作区。' : '该素材已经登记过了。'
  })
}
function download() {
  run(async () => {
    const blob = await (await request(`${path}/export`, {})).blob()
    const a = document.createElement('a')
    a.href = URL.createObjectURL(blob); a.download = `person-${id}.aip`; a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 30000)
  })
}
</script>

<template>
  <section class="studio">
    <dialog ref="drawer" class="nav-drawer" aria-label="工作区导航" @click.self="drawer?.close()"></dialog>
    <Teleport to=".nav-drawer" :disabled="!mobile" defer>
      <div class="rail">
        <div class="rail-logo"><img :src="mark" alt="">AIF<span class="spacer"/><button v-if="mobile" aria-label="关闭导航" @click="drawer?.close()"><X/></button></div>
        <button class="who" aria-label="我的数字人" :disabled="busy" @click="emit('library')">
          <img :src="image" alt=""><span><strong>{{person.display_name}}</strong><small>{{person.bio||'我的数字人'}}</small></span><ChevronsUpDown/>
        </button>
        <button class="new-thread" :disabled="busy" @click="conversation()"><Plus/>{{drafts.has('')&&cid?'继续新对话草稿':'新对话'}}</button>
        <label class="history-search" v-if="sessions.length">
          <Search/><input type="search" aria-label="搜索历史对话" v-model="historyQuery" placeholder="搜索标题、日期或草稿" @keydown.esc.stop="historyQuery=''">
        </label>
        <nav class="threads" aria-label="最近对话">
          <small><History/>最近对话</small>
          <button v-for="s in shownSessions" :key="s.conversation_id" :disabled="busy" :aria-current="cid===s.conversation_id && tab==='工作台'?'page':undefined" @click="conversation(s.conversation_id)">
            <span :title="s.title">{{s.title||'未命名对话'}}</span>
            <small>{{date(s.updated_at)}} <em v-if="drafts.has(s.conversation_id)">草稿</em></small>
          </button>
          <button v-if="sessions.length&&!shownSessions.length" @click="historyQuery=''">无匹配，清除搜索</button>
          <small v-if="!sessions.length">对话会保存在这里</small>
        </nav>
        <details class="preferences" ref="optionsPanel">
          <summary><Settings2/>设置与成长</summary>
          <button :disabled="busy" @click="navigate('成长')"><Sprout/>学习和记忆</button>
          <button :disabled="busy" @click="navigate('构成')"><UserRoundPen/>基础完善</button>
          <button :disabled="busy" @click="drawer?.close();emit('extensions')"><Puzzle/>扩展管理</button>
          <button :disabled="busy" @click="drawer?.close();emit('models')"><SlidersHorizontal/>模型设置</button>
        </details>
      </div>
    </Teleport>
    <div class="stage-content">
      <div class="trail">
        <button v-if="mobile" class="plain" aria-label="打开导航" @click="drawer?.showModal()"><Menu/></button>
        <button class="plain" :disabled="busy" @click="emit('library')">{{person.display_name}}</button><ChevronRight/>
        <button v-if="tab!=='工作台'" class="plain" :disabled="busy" @click="navigate('工作台')">返回工作台</button>
        <strong v-if="!mobile || tab==='工作台'">{{deskTask && tab==='记录'?'任务详情':locationTitle}}</strong>
        <span class="spacer"/>
        <button v-if="tab==='工作台'" class="plain journal" :disabled="busy" @click="openQueue('全部')"><Inbox/>工作记录 <b v-if="shortcuts.length">{{shortcuts[0].n}} {{shortcuts[0].key}}</b></button>
        <button v-else-if="tab==='记录'&&deskTask" class="plain" :disabled="busy" @click="deskTask=''">工作记录</button>
      </div>
      <div class="canvas" :class="{talking:tab==='工作台'}">
        <nav v-if="isSetup" class="subpages" aria-label="基础完善">
          <button v-for="[key,name,icon] in settings" :key="key" :disabled="busy" :aria-current="key===tab" @click="navigate(key)"><component :is="icon"/>{{name}}</button>
        </nav>
    <div v-if="returnTitle && (isSetup||tab==='成长')" class="return-task row">
      <span>正在改进 · {{returnTitle}}</span><button :disabled="busy" @click="navigate('记录')">返回原任务</button>
    </div>
    <details v-if="detail && tab==='构成'">
      <summary>人物资料 · {{ detail.person.lifecycle_state==='active'?'使用中':detail.person.lifecycle_state==='paused'?'已停用':'已归档' }}</summary>
      <form class="pane" @submit.prevent="saveProfile">
        <label>名称<input v-model="profile.name" maxlength="40" required></label>
        <PersonDetails v-model:gender="profile.gender" v-model:month="profile.birth_month" v-model:age="profile.age"/>
        <label>简介<input v-model="profile.bio" maxlength="160"></label>
        <label>状态<select v-model="profile.state"><option value="active">启用</option><option value="paused">停用</option><option value="archived">归档</option></select></label>
        <small>停用和归档保留数据，停止发起新对话和任务。选择启用可恢复。</small>
        <button class="primary" :disabled="busy || !profile.name.trim()">保存资料</button>
      </form>
    </details>
    <p role="alert" v-if="error">{{ error }}</p><p role="status" v-if="notice">{{ notice }}</p>
    <template v-if="detail">
      <div v-show="tab==='工作台'" class="thread" :class="{fresh:!cid&&!messages.length}">
          <div class="log" ref="log" role="log" @scroll.passive="onScroll">
            <div v-if="!cid&&!messages.length" class="welcome"><img :src="image" alt="">
              <h1>我是 {{person.display_name}}</h1>
              <p>今天想让我完成什么？</p>
              <div v-if="shortcuts.length" class="next-actions">
                <button v-for="s in shortcuts" :key="s.key" :disabled="busy" @click="openQueue(s.key)">{{s.key}} · {{s.n}}</button>
              </div>
              <button class="plain last-session" v-if="sessions.length" :disabled="busy" @click="conversation(sessions[0].conversation_id)">继续上次对话 · {{sessions[0].title||'未命名对话'}}</button>
            </div>
            <div v-for="(msg,index) in messages" :key="index" class="message" :class="msg.role">
              <img v-if="msg.role==='assistant'" :src="image" :alt="person.display_name">
              <div v-if="msg.role==='assistant'" class="response">
                <ContentView :text="msg.content"><div class="markdown" v-html="render(msg.content) || (busy ? '正在回复…' : '（空消息）')"></div></ContentView>
                <div class="reply-links" v-if="msg.content && !busy">
                  <button v-if="msg.tools?.some(t=>t.startsWith('code.'))" @click="viewProjects">查看项目文件</button>
                  <button v-if="msg.tools?.includes('memory.propose')" @click="learningPanel='memories';navigate('成长')">审核记忆</button>
                  <template v-if="msg.tools?.includes('capability.gap')">
                    <button @click="prototype(msg.seq)">授权开发原型</button>
                    <button @click="discussGap(msg.content)">讨论可选方案</button>
                    <button @click="navigate('能力')">查看已有能力</button>
                  </template>
                  <button v-if="msg.tools?.includes('knowledge.propose')" @click="learningPanel='documents';navigate('成长')">核对判断依据</button>
                  <button class="copy-reply" @click="copyReply(index,msg.content)"><Copy/>{{copied===index?'已复制':'复制'}}</button>
                  <details><summary>使用这条回复</summary>
                    <button @click="planFrom(index)">转为工作目标</button>
                    <button @click="learnFrom(msg.content,false)">整理为记忆</button>
                    <button @click="learnFrom(msg.content,true)">提炼为学习目标</button>
                  </details>
                </div>
              </div>
              <div v-else>{{ msg.content }}</div>
            </div>
            <ConversationWork v-if="cid && tab==='工作台' && !busy" :key="cid+traceVersion" :person="id" :cid="cid" :messages="messages" @investigate="continueInvestigation" @check="reviewCheck" @revise="reviseInChat" @go="openThread" @loaded="scroll()"/>
          </div>
          <div class="jump" v-if="!follow && messages.length">
            <button @click="scroll(true)"><ArrowDown/>回到最新</button>
          </div>
          <div class="composer">
            <div v-if="videoMode" class="row wrap">
              <select v-if="videoFlows.length>1" aria-label="视频流程" v-model="videoFlow" :disabled="busy"><option value="">选择视频流程</option><option v-for="f in videoFlows" :key="f">{{f}}</option></select>
              <select aria-label="视频来源文章" style="max-width:100%;flex:1;min-width:0" v-model="videoDoc" :disabled="busy"><option :value="undefined">选择知识库文章</option><option v-for="d in videoDocs" :key="d.document_id" :value="d">{{d.rel_path}} · v{{d.current_revision}}</option></select>
              <button class="primary" :disabled="busy||!videoDoc||!videoFlow||!modelKnown" @click="send()">{{busy?'制作中…':'发送制作请求'}}</button>
            </div>
            <textarea v-else ref="inputBox" v-model="draft" :disabled="busy" maxlength="16000" rows="2" aria-label="消息" placeholder="描述你的目标，或告诉我哪里需要改进…" @keydown="onKey"></textarea>
            <div class="row">
              <button class="plain" :disabled="busy" :aria-pressed="videoMode" @click="chooseVideo">{{videoMode?'返回对话':'制作视频'}}</button>
              <select aria-label="模型" v-model="model" :disabled="(!!cid && !unbound) || busy">
                <option v-if="unbound" disabled value="">请选择对话模型</option><option value="mock">离线回声</option><option v-for="m in home.models" :key="m.id" :value="m.id">{{ m.id }} · {{ m.model }}</option>
                <option v-if="model && !modelKnown" :value="model">{{ model }}（未配置）</option>
              </select>
              <button v-if="!home.models.length" class="plain" :disabled="busy" @click="emit('models')">添加模型</button>
              <span class="spacer"></span><small v-if="draft.length>14000">{{draft.length}} / 16000</small><button v-if="!videoMode" class="primary send" aria-label="发送" :disabled="!draft.trim() || busy || !modelKnown" @click="send()"><ArrowUp/></button>
            </div>
          </div>
          <small v-if="videoMode" class="hint">{{videoAuto?'Auto 已开启，自动审稿并使用已绑定的语音服务，可能计费。':'生成初稿后等待你审核。'}}成片保存在当前对话，不自动发布。</small>
          <small v-else class="hint">{{ !model?'首次发送前请选择模型。':model==='mock' ? '离线回声仅重复输入，不生成智能回复。' : '对话与上下文将发送至所选模型服务。' }}{{ cid && !unbound ? ' 切换模型请新建对话。' : '' }}</small>
        </div>
        <dialog class="project-results thread-detail" ref="threadDialog" aria-label="对话任务详情" @close="closeThread" @cancel="busy && $event.preventDefault()">
          <ThreadTask v-if="threadTask" :key="threadTask" :person="id" :task="threadTask"
            @busy="threadBusy" @open="threadTask=$event" @changed="traceVersion++"
            @close="threadDialog?.close()" @conversation="threadDialog?.close()"
            @improve="(page,key,title)=>{threadDialog?.close();improve(page,key,title)}"/>
        </dialog>
        <dialog class="project-results" ref="projects" @close="showFiles=false" @cancel="busy && $event.preventDefault()">
          <button class="plain" :disabled="busy" @click="projects?.close()"><X/>返回</button>
          <Code v-if="showFiles" :person="id" :models="home.models" :reload="reload" @busy="busy=$event"/>
        </dialog>
      <section v-if="tab==='人格'" class="inner persona">
        <div class="inner-head">
          <div><div class="inner-title"><h2>人格设定</h2>
            <span class="pill" :class="changed?'warn':detail.base?'ok':''">{{changed?'有未发布的修改':detail.base?'已发布':'尚未发布'}}</span>
          </div><p>设定 {{person.display_name}} 的身份、说话方式和做事原则。</p></div>
          <div class="inner-controls">
            <button v-if="changed" class="plain" :disabled="busy" @click="discardDraft"><RotateCcw/>放弃修改</button>
            <button v-if="detail.person.lifecycle_state!=='active'" @click="navigate('构成')">请先启用数字人</button>
            <button v-else-if="!persona.trim() || (!changed && detail.base)" class="primary" :disabled="busy" @click="editDraft"><PenLine/>{{persona.trim()?'编辑人格':'填写人格'}}</button>
            <button v-else class="primary" :disabled="busy" @click="publish"><CircleCheck/>发布人格</button>
          </div>
        </div>
        <p v-if="!detail.snapshot_matches" role="status">当前发布的人格尚未保存到人物版本。<button class="plain" @click="navigate('版本')">前往保存版本</button></p>
        <div class="split">
          <div class="surface">
            <div class="inner-controls">
              <div class="segments">
                <button :aria-pressed="!previewPersona" @click="previewPersona=false"><PenLine/>编辑</button>
                <button :aria-pressed="previewPersona" @click="previewPersona=true"><Eye/>预览</button>
              </div>
              <span class="spacer"></span>
              <button v-if="!previewPersona" class="plain" :disabled="busy" @click="fillTemplate"><NotebookPen/>填入模板</button>
            </div>
            <textarea v-show="!previewPersona" ref="writing" v-model="persona" aria-label="人格设定" maxlength="32000" :disabled="busy" placeholder="我是……&#10;&#10;我为谁工作？我希望帮助他们解决什么问题？&#10;&#10;我通常如何回应？遇到不确定的信息时，我会……"></textarea>
            <article v-if="previewPersona" class="markdown persona-preview" v-html="render(persona||'还没有内容，切换到编辑开始写作。')"></article>
            <details v-if="changed && detail.persona" class="baseline"><summary>对照当前生效的人格</summary><article class="markdown" v-html="render(detail.persona)"></article></details>
            <div class="row"><small>{{changed?'尚未发布，关闭页面会丢失修改':'发布后，下一轮对话生效'}}</small><span class="spacer"></span><small>{{persona.length.toLocaleString()}} / 32,000</small></div>
          </div>
          <div class="flow">
            <div class="surface flow">
              <div class="inner-title"><span class="glyph"><UserRoundPen/></span><h3>补充职业与目标</h3></div>
              <p class="sub">填写后追加到草稿末尾，原有内容会保留。</p>
              <form class="flow" @submit.prevent="addRole">
                <label>职业<input v-model.trim="profession" required placeholder="例如，技术自媒体人"></label>
                <label>服务对象<input v-model.trim="audience" required placeholder="例如，数据库开发者"></label>
                <label>长期目标<input v-model.trim="mission" required placeholder="例如，用实验讲解源码"></label>
                <button :disabled="busy||!profession||!audience||!mission">写入人格草稿</button>
              </form>
            </div>
            <div class="surface flow">
              <div class="inner-title"><HistoryIcon/><h3>人格版本</h3></div>
              <small>{{detail.base?'正在使用已发布的人格':'首次发布后会生成版本'}}</small>
        <details v-if="detail.history.some(r=>r.status==='archived')">
          <summary>查看历史版本与恢复</summary>
          <button v-for="r in detail.history.filter(r=>r.status==='archived')" :key="r.revision_id" class="plain" :disabled="busy" @click="compareRevision(r.revision_id)">比较 {{ r.published_at ? date(r.published_at) : '' }} · {{ r.revision_id.slice(-8) }}</button>
          <template v-if="selected">
            <p>与 {{ selected.slice(-8) }} 比较，减号表示当前内容，加号表示恢复后的内容。</p>
            <pre style="white-space:pre-wrap;overflow-wrap:anywhere">{{ difference || '两版内容一致' }}</pre>
            <button :disabled="busy || !difference || persona!==detail.persona || detail.person.lifecycle_state!=='active'" @click="restoreRevision">恢复为新修订</button>
          </template>
        </details>
            </div>
          </div>
        </div>
      </section>
      <div v-if="tab==='素材'" class="inner assets">
        <Workshop identity :media-update="mediaUpdate" @media="emit('media')" :initial="initialRole" @role="initialRole=$event" :person="person" :detail="detail" :reload="reload" @busy="busy = $event" />
        <details class="surface extra"><summary><Archive/> 作品与其他素材 · {{detail.assets.length}}</summary><p>登记图片、音频和视频（单个最大 32 MiB）。素材独立保存，不会自动绑定为形象或声音。</p>
        <input hidden ref="upload" type="file" accept=".png,.jpg,.jpeg,.webp,.gif,.wav,.mp3,.flac,.m4a,.ogg,.mp4,.mov,.webm,.mkv" @change="addAsset">
        <button :disabled="busy" @click="upload?.click()"><Upload/> 添加素材</button>
        <div class="list"><div v-for="a in detail.assets" :key="a.id" class="row"><small>{{ kinds[a.kind] || a.kind }}</small>{{ a.name || '未命名素材' }}<span class="spacer"></span><small>{{ date(a.date) }}</small></div></div>
        </details>
      </div>
      <WorkDesk @conversation="conversation" :inbox="inbox" :draft="assignment" :name="person.display_name" v-if="tab==='记录'" v-model:task="deskTask" :person="id" @go="openCard" @improve="improve" @busy="busy=$event"/>
      <Work :draft="assignment" v-if="tab==='目标'" :initial="goalId" @selected="goalId=$event" @improve="improve" :key="id" :person="id" :models="home.models" :reload="reload" @capabilities="navigate('能力')" @busy="busy=$event"/>

      <Growth @conversation="conversation" :draft="learningDraft" v-if="tab==='成长'" v-model:panel="learningPanel" :key="id" :person="id" @busy="busy=$event" />
      <Workshop @improve="improve" :initial-task="reviewTask" @opened="reviewTask=''" v-if="tab==='制作'" :person="person" :detail="detail" :reload="reload" @busy="busy = $event" />
      <Overview v-if="tab==='构成'" :person="person" :detail="detail" :reload="reload" @go="openCard" @busy="busy=$event" />
      <PersonCapabilities v-if="tab==='能力'" :person="id" :reload="reload" @busy="busy=$event" />
      <section v-if="tab==='版本'" class="inner versions">
        <div class="inner-head">
          <div><div class="inner-title"><h2>版本记录</h2><span class="pill ok"><GitBranch/>{{detail.person.current_branch}}</span></div>
          <p>保存数字人的当前状态，随时比较或恢复历史版本。</p></div>
          <button v-if="detail.commits.length" :disabled="busy" @click="download"><Download/>导出最新 .aip</button>
        </div>
        <div class="surface flow">
          <h3>保存新版本</h3>
          <div v-if="changed" class="row"><span class="pill warn">人格草稿未发布</span><button class="plain" @click="navigate('人格')">前往发布</button></div>
          <form class="row" @submit.prevent="commit"><input aria-label="版本说明" v-model="note" required maxlength="160" placeholder="描述本次变化，例如，更新讲解风格和片头"><button class="primary" :disabled="busy || !note.trim()">保存版本</button></form>
          <small>导出使用最新保存的版本。对话、未发布的草稿和独立登记的素材不包含在内。</small>
        </div>
        <Versions :detail="detail" :dirty="changed" :locked="busy" @busy="busy=$event" @changed="refresh().then(props.reload).catch(e=>error=explain(e))" />
      </section>
    </template>
      </div>
    </div>
  </section>
</template>

<style scoped>
.return-task{background:#e4f2ec;padding:10px 14px;border-radius:12px;margin:14px 0;font-size:14px}
.return-task span{flex:1;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}

.versions form input{flex:1 1 220px}.versions .pill{overflow-wrap:anywhere;white-space:normal}
.persona textarea,.persona-preview{height:clamp(330px,48vh,620px);margin:16px 0;padding:19px;overflow:auto;line-height:1.9;font-size:15px;border:1px solid var(--line);border-radius:12px;background:#fcfdfc}
.persona pre{max-height:340px;overflow:auto}
.extra{margin-top:18px}.extra svg{vertical-align:middle}
.extra p{margin:12px 0}
</style>
