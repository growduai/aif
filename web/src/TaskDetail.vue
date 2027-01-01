<script setup lang="ts">
import TaskBrief from './TaskBrief.vue'
import ContentView from './ContentView.vue'
import {readable,taskName} from './readable'
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import { render } from './render'
import { Upload, X, Download, FileText, Film, AudioLines, Image, BookOpen } from 'lucide-vue-next'
import { api, explain, request, stateLabel, type Account, type Artifact, type TaskDetail } from './api'

const props = defineProps<{ person: string; task: string }>()
const emit = defineEmits<{ conversation:[id:string]; improve:[page:string,id:string,title:string]; busy: [value: boolean]; close: []; changed: []; open: [task: string] }>()
const data = ref<TaskDetail>(), busy = ref(false), error = ref(''), notice = ref('')
const note = ref(''), body = ref(''), mode = ref<'' | 'return' | 'revise'>('')
const report = ref('')
const resolveFor = ref(''), resolveRefs = ref('')
const RESOLVE_DEFAULT = '{\n  "note": "人工核实：该步骤已在外部实际完成",\n  "verified_by": "user"\n}'
function startResolve(step: string) { resolveFor.value = step; resolveRefs.value = RESOLVE_DEFAULT }
async function runResolve() {
  let refs: unknown
  try { refs = JSON.parse(resolveRefs.value) } catch { error.value = '证据引用必须是合法 JSON。'; return }
  if (!refs || typeof refs !== 'object' || Array.isArray(refs)) { error.value = '证据引用必须是 JSON 对象。'; return }
  const s = resolveFor.value
  await run(async () => { data.value = await (await request(`people/${props.person}/tasks/${props.task}/resolve`, { step: s, confirm: true, output_refs: refs })).json(); resolveFor.value = '' }, '已回填证据，任务转为已暂停；核对后点「继续执行」。')
}
async function runReset(step: string) {
  if (!confirm('请确认这一步在外部确实没有产生任何副作用（未上传、未发布、未写入）。确认后步骤将回到待执行，下次继续时会重新执行。')) return
  await run(async () => { data.value = await (await request(`people/${props.person}/tasks/${props.task}/resolve`, { step, reset: true })).json(); resolveFor.value = '' }, '已重置该步骤，任务转为已暂停；点「继续执行」重跑。')
}
const reportSummary = ref('')
const accounts = ref<Account[]>([]), submitFor = ref<Artifact>(), submitAccount = ref(''), submitTitle = ref(''), cover = ref<File>(), coverPick = ref<HTMLInputElement>()
const checkFor = ref<Artifact>(), platform = ref('wechat'), account = ref(''), visibility = ref('public')
const state = computed(() => data.value?.task.state || '')
function can(a: string) { return !!data.value?.actions.includes(a) && !busy.value }
async function run(fn: () => Promise<void>, done?: string) {
  if (busy.value) return
  error.value = ''; notice.value=''; busy.value = true; emit('busy', true)
  try { await fn(); if (done) notice.value = done; emit('changed') } catch(e) { error.value = explain(e) } finally { busy.value = false; emit('busy', false) }
}
let watching=false,closed=false
const poll=window.setInterval(async()=>{
  if(closed||watching||busy.value||document.hidden||state.value!=='Running')return
  watching=true
  const previous=data.value
  try{
    const next=await api<TaskDetail>(`people/${props.person}/tasks/${props.task}`)
    if(closed||busy.value||data.value!==previous)return
    data.value=next
    if(next.task.state!=='Running'){
      body.value=next.review?.body||''
      notice.value='当前状态 · '+stateLabel(next.display_state)
      if(previews.value.length)void preview(previews.value[0].a)
      emit('changed')
    }
  }catch(e){if(!closed)error.value=explain(e)}
  finally{watching=false}
},3000)
onBeforeUnmount(()=>{closed=true;window.clearInterval(poll)})
function startTask(){
  if (confirm('确认执行此任务？请先核对操作和输入。外部扩展将以本机用户权限运行，仅执行可信扩展。')) apply('resume',{},'已提交执行，请核对任务状态与产物。')
}
async function apply(path: string, payload: object, done: string) {
  const review=data.value?.review
  if(review && ['accept','return','revise'].includes(path))payload={...payload,revision:review.revision,sha256:review.sha256}
  await run(async () => { data.value = await api<TaskDetail>(`people/${props.person}/tasks/${props.task}/${path}${path==='resume'?'?background=true':''}`, payload)
    const next=(data.value as TaskDetail & {continuation?:{task?:string;paused?:boolean;reason?:string}}).continuation
    if(next?.task){ emit('changed');emit('open',next.task);return }
    if(next?.paused){notice.value='已通过审核，自动制作暂停。'+(next.reason||'请检查后续任务、分镜和语音服务。');emit('changed');return}
    if(path==='revise'||path==='return'){body.value=data.value.review?.body||'';note.value=''}
    if(path==='resume' && previews.value.length)void preview(previews.value[0].a)
    notice.value = path==='resume' && data.value.task.state==='ReviewRequired'?'执行完成，请核对下方成果并决定通过或退回。':path==='accept' && data.value.task.state==='Completed'?'已通过审核，任务已完成。':done; mode.value = '' })
}
const interactive=computed(()=>data.value?.review?.artifact_kind==='interactive_source')
const types = {
  interactive_html:['互动作品',BookOpen],
  document:['文章',BookOpen],video:['视频',Film],pdf:['PDF',FileText],
  audio:['配音',AudioLines],cover:['封面',Image],image:['配图',Image],narration:['解说稿',FileText]
} as const
type Format=keyof typeof types
function format(a:Artifact):Format|undefined{
  if(a.path.toLowerCase().endsWith('.md'))return a.kind==='narration'?'narration':'document'
  if(['interactive_html','video','audio','pdf'].includes(a.kind))return a.kind as Format
  if(['image','cover'].includes(a.kind)&&/\.(png|webp|jpe?g)$/i.test(a.path))return a.kind as Format
}
const previews=computed(()=>(data.value?.artifacts||[]).flatMap(a=>{
  const kind=format(a)
  return kind?[{a,kind,key:a.step+':'+a.index}]:[]
}).sort((l,r)=>Object.keys(types).indexOf(l.kind)-Object.keys(types).indexOf(r.kind)))
const active=ref<Artifact>(),reading=ref(''), media=ref(''), mediaKind=ref<Format>()
const previewBusy=ref(false),previewError=ref(''),viewer=ref<HTMLElement>()
let serial=0
function release(){
  URL.revokeObjectURL(media.value)
  media.value=reading.value=previewError.value=''
}
onBeforeUnmount(()=>{serial++;release()})
async function preview(a:Artifact,scroll=false){
  const id=++serial
  release()
  active.value=a
  mediaKind.value=format(a)
  if(a.kind==='interactive_html'){
    previewBusy.value=false
    media.value='/interactive/'+[props.person,props.task,a.step,a.index].map(encodeURIComponent).join('/')
    return
  }
  previewBusy.value=true
  if(scroll)viewer.value?.scrollIntoView({block:'start'})
  try{
    const blob=await (await request(`people/${props.person}/tasks/${props.task}/artifacts/${a.step}/${a.index}`)).blob()
    if(id!==serial)return
    if(mediaKind.value==='document'||mediaKind.value==='narration'){
      const text=await blob.text()
      if(id===serial)reading.value=render(text.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n/,''))
    }else{
      const ext=a.path.split('.').pop()?.toLowerCase()||''
      const mime:Record<string,string>={mp4:'video/mp4',webm:'video/webm',pdf:'application/pdf',wav:'audio/wav',mp3:'audio/mpeg',png:'image/png',jpg:'image/jpeg',jpeg:'image/jpeg',webp:'image/webp'}
      media.value=URL.createObjectURL(blob.slice(0,blob.size,mediaKind.value==='pdf'?'application/pdf':mime[ext]||'application/octet-stream'))
    }
  }catch(e){if(id===serial)previewError.value=explain(e)}
  finally{if(id===serial)previewBusy.value=false}
}
async function openArtifact(a: Artifact, download: boolean) {
  await run(async () => {
    const blob = await (await request(`people/${props.person}/tasks/${props.task}/artifacts/${a.step}/${a.index}`)).blob()
    if ((a.kind === 'check_report' || a.kind === 'publish_receipt') && !download) {
      report.value = await blob.text()
      try {
        const r = JSON.parse(report.value)
        reportSummary.value = r.state === 'draft_created' ? `草稿已创建：${r.title || '无标题'} · 账号 ${r.account || '未知'} · media_id ${r.media_id}。尚未群发。`
          : r.state === 'draft' ? `草稿仍在后台：${r.title || r.media_id} · 账号 ${r.account || '未知'}。尚未群发。`
          : r.publishable ? `可以发布：${r.platform} 的检查项均已通过。` : `暂不能发布：${(r.blocking || []).join('、')}${r.effect === 'none' ? '。本次只做了检查，没有上传或发布。' : ''}`
      } catch { reportSummary.value = '' }
      return
    }
    const url = URL.createObjectURL(blob)
    if (download) { const el = document.createElement('a'); el.href = url; el.download = a.path.split('/').pop() || a.kind; el.click(); setTimeout(() => URL.revokeObjectURL(url), 30000) }
    else window.open(url, '_blank')
  })
}
function startCheck(a: Artifact) {
  checkFor.value = a
  platform.value = a.kind === 'video' ? 'bilibili' : 'wechat'
}
async function runCheck() {
  const a = checkFor.value
  if (!a || !account.value.trim()) return
  await run(async () => {
    const next = await (await request(`people/${props.person}/tasks/check`, { source: props.task, step: a.step, index: a.index, platform: platform.value.trim(), account: account.value.trim(), visibility: visibility.value })).json() as TaskDetail
    checkFor.value = undefined; account.value = ''
    emit('changed'); emit('open', next.task.task_id)
  }, '已创建分发检查任务。')
}
async function queryPublishStatus(a: Artifact) {
  await run(async () => {
    const next = await (await request(`people/${props.person}/tasks/status`, {
      source: props.task, step: a.step, index: a.index,
    })).json() as TaskDetail
    emit('changed'); emit('open', next.task.task_id)
  }, '已查询公众号草稿状态。')
}
const wechatAccounts = computed(() => accounts.value.filter(a => a.platform === 'wechat'))
const adding = ref(false), alias = ref(''), appid = ref(''), secret = ref('')
function resetAccount() {
  adding.value = false
  alias.value = appid.value = secret.value = ''
}
async function addAccount() {
  await run(async () => {
    try {
      accounts.value = await api<Account[]>('accounts', { id: alias.value, appid: appid.value, secret: secret.value })
      submitAccount.value = alias.value
      resetAccount()
    } finally { secret.value = '' }
  }, '账号已保存到本机。尚未连接微信验证。')
}
function startSubmit(a: Artifact) {
  resetAccount()
  cover.value = undefined
  submitFor.value = a
  submitAccount.value = wechatAccounts.value[0]?.id || ''
  submitTitle.value = (data.value?.task.title || '').replace(/^(图文适配|公众号草稿) · /, '')
}
function onCover(e: Event) { cover.value = (e.target as HTMLInputElement).files?.[0] }
async function runSubmit() {
  const a = submitFor.value
  const file = cover.value
  if (!a || !file) return
  if (!confirm(`即将把已审核图文和封面发送到公众号账号「${submitAccount.value}」，创建标题为「${submitTitle.value.trim()}」的草稿。此操作会上传内容，但不会群发。是否继续？`)) return
  await run(async () => {
    const form = new FormData()
    form.append('source', props.task); form.append('step', a.step); form.append('index', String(a.index))
    form.append('account', submitAccount.value); form.append('title', submitTitle.value.trim()); form.append('cover', file)
    const next = await (await request(`people/${props.person}/tasks/submit`, form)).json() as TaskDetail
    submitFor.value = undefined; cover.value = undefined
    if (coverPick.value) coverPick.value.value = ''
    emit('changed'); emit('open', next.task.task_id)
  }, '已提交创建草稿。')
}
const drafting=ref(false)
function narrate(){
  const speech=data.value?.speech
  if(!speech || speech.error || !speech.resume && !confirm(`将这 ${speech.lines.length} 句讲解及音色参数发送给 ${speech.provider} 合成配音，可能计费。已合成的相同片段会复用。继续吗？`))return
  run(async()=>{
    drafting.value=true
    try {
      const r=await (await request(`people/${props.person}/tasks/${props.task}/narrate`,{plan:speech.digest,resume:speech.resume,allow_remote:!speech.resume,sha256:data.value?.review?.sha256})).json()
      emit('open',r.task_id)
    } finally { drafting.value=false }
  })
}
function accept() {
  const sha = data.value?.review?.sha256
  if (!confirm(interactive.value ? '确认这版互动作品？已授权 Auto 互动配音的组合请求将继续制作样片，可能产生费用。' : sha ? '接受这版口播稿？接受后任务完成，录音与后续产物以这一版为准。' : '接受审核？接受后任务完成。')) return
  apply('accept', sha ? { sha256: sha } : {}, '已接受。')
}
function cancel() {
  if (confirm('取消任务？未完成的步骤不会再执行。')) apply('cancel', {}, '已取消。')
}
const preserved=ref('')
async function reloadTask(){
  const latest=await api<TaskDetail>(`people/${props.person}/tasks/${props.task}`)
  if(mode.value==='return' && note.value.trim())preserved.value=note.value
  if(mode.value==='revise' && body.value!==data.value?.review?.body)preserved.value=body.value
  mode.value=''
  note.value=''
  serial++
  release()
  previewBusy.value=false
  active.value=undefined
  data.value=latest
  body.value = data.value?.review?.body || ''
  if((!data.value?.review || interactive.value) && previews.value.length)void preview(previews.value[0].a)
}
onMounted(() => run(async () => {
  accounts.value = await api<Account[]>('accounts').catch(() => [])
  await reloadTask()
}))
const fileNames:Record<string,string>={interactive_source:'作品源文件',interactive_html:'互动网页',video:'讲解视频',document:'文章',pdf:'阅读文档',cover:'封面',image:'配图',audio:'配音',narration:'解说稿',storyboard:'分镜',subtitle:'字幕'}
function summary(v: unknown) { const s = JSON.stringify(v); return s && s !== 'null' ? (s.length > 120 ? s.slice(0, 120) + '…' : s) : '' }
</script>

<template>
  <section class="task" aria-label="任务详情">
    <div class="row"><h3>{{ taskName(data?.task.title || '任务详情') }}</h3><small v-if="data">{{stateLabel(data.display_state)}}</small>
      <span class="spacer"></span><button v-if="data?.conversation" :disabled="busy" @click="emit('conversation',data.conversation)">回到发起对话</button><button class="plain" :disabled="busy" @click="emit('close')"><X/> 收起</button></div>
    <p v-if="!data && !error">正在读取…</p>
    <div role="alert" v-if="error">{{error}} <button :disabled="busy" @click="run(reloadTask,'已读取最新状态，请重新核对内容。')">重新加载任务</button></div>
    <details v-if="preserved" open><summary>上次未提交的文字 · 仅供对照</summary><textarea readonly aria-label="上次未提交的文字" rows="4" :value="preserved"></textarea></details>
    <p role="status" v-if="notice">{{ notice }}</p>
    <template v-if="data">
      <p v-if="state==='Running'" role="status">正在后台执行，可关闭此页。暂停或取消会阻止后续步骤，已发出的请求仍可能完成。</p>
      <p v-if="data.task.stop_reason && ['Paused', 'NeedsHuman', 'Failed'].includes(state)" class="stop">停止原因：{{ data.task.stop_reason }}</p>
      <TaskBrief v-if="data.task.goal && state==='Planned'" :goal="data.task.goal" planned/>
      <details v-else-if="data.task.goal"><summary>查看原始任务要求</summary><small>任务编号 {{data.task.task_id}}</small><TaskBrief :goal="data.task.goal" :planned="false"/></details>
      <p role="alert" v-if="data.verified===false">交付记录或文件校验失败，请先检查原始产物。已暂停审核和配音。</p>
      <small v-else-if="data.verified && data.artifacts.length">已复核登记的交付证据 · 内容质量仍需审核</small>
      <template v-if="data.artifacts.length">
        <div v-if="previews.length" class="delivery" ref="viewer">
          <div class="row preview-bar">
            <button v-for="item in previews" :key="item.key" :aria-pressed="active===item.a" :title="item.a.path" @click="preview(item.a)">
              <component :is="types[item.kind][1]"/>{{types[item.kind][0]}}{{previews.filter(p=>p.kind===item.kind).length>1?' '+(previews.filter(p=>p.kind===item.kind).indexOf(item)+1):''}}
            </button>
            <span class="spacer"/>
            <button class="plain" v-if="active && !(interactive && state!=='Completed' && active.kind==='interactive_html')" :disabled="busy" @click="openArtifact(active,true)"><Download/>下载当前文件</button>
          </div>
          <p role="status" v-if="previewBusy">正在打开文件…</p>
          <p role="alert" v-else-if="previewError">{{previewError}} <button v-if="active" @click="preview(active)">重新读取</button></p>
          <article v-else-if="reading" :key="active?.sha256" class="markdown manuscript" tabindex="0" v-html="reading"></article>
          <div class="screen" v-else-if="media">
            <iframe v-if="mediaKind==='interactive_html'" title="互动作品预览" sandbox="allow-scripts" :src="media"></iframe>
            <video v-else-if="mediaKind==='video'" :src="media" controls playsinline></video>
            <audio v-else-if="mediaKind==='audio'" :src="media" controls></audio>
            <iframe v-else-if="mediaKind==='pdf'" title="阅读文档" :src="media"></iframe>
            <img v-else :src="media" :alt="active?.path">
          </div>
        </div>
        <details class="files" :open="!previews.length || state==='Completed'">
          <summary>全部交付文件 · {{data.artifacts.length}}</summary>
        <ul class="artifacts">
          <li v-for="a in data.artifacts" :key="a.step + a.index"><code>{{fileNames[a.kind]||a.kind}}</code><span :title="a.sha256">{{ a.path.split('/').pop() }}</span>
            <button v-if="format(a)" @click="preview(a,true)">预览</button>
            <button v-else-if="a.kind==='preview'" @click="openArtifact(a,false)">打开预览</button>
            <button v-else-if="a.kind==='check_report' || a.kind==='publish_receipt'" @click="openArtifact(a, false)">{{ report ? '重新查看' : '查看' }}</button>
            <button v-if="a.kind==='publish_receipt'" @click="queryPublishStatus(a)">查询草稿状态</button>
            <button v-else-if="!interactive || state==='Completed' || a.kind!=='interactive_html'" class="plain" @click="openArtifact(a, true)">下载</button>
            <button v-if="state==='Completed' && ['article_bundle','video'].includes(a.kind)" @click="startCheck(a)">分发前检查</button>
            <button v-if="state==='Completed' && a.kind==='article_bundle'" @click="startSubmit(a)">创建公众号草稿</button></li>
        </ul>
        </details>
        <form v-if="checkFor" class="row wrap check" @submit.prevent="runCheck">
          <input aria-label="平台" v-model="platform" required maxlength="40" list="platforms">
          <datalist id="platforms"><option v-for="p in ['wechat','toutiao','bilibili','douyin','channels']" :key="p" :value="p"></option></datalist>
          <input aria-label="账号引用" v-model="account" required maxlength="120" placeholder="账号引用，例如 main">
          <select aria-label="可见范围" v-model="visibility"><option value="public">公开</option><option value="private">仅自己</option><option value="unlisted">不公开列出</option></select>
          <button class="primary" :disabled="busy || !account.trim()">开始检查</button>
          <button type="button" @click="checkFor = undefined">取消</button>
          <small>只读检查：核对交付物摘要及当前已实现的检查项，不上传不发布；检查通过不代表平台最终接受。</small>
        </form>
        <p v-if="report" class="stop">{{ reportSummary }}</p>
        <details v-if="report"><summary>查看检查详情</summary><ContentView :text="report"/></details>
        <form v-if="submitFor && adding" class="check" @submit.prevent="addAccount">
          <h4>添加公众号账号</h4>
          <small>本工作区的数字人共用账号。密钥明文保存在本机 config/accounts.json，请妥善保管工作区和备份。</small>
          <label>账号引用<input v-model.trim="alias" required maxlength="64" pattern="[a-z0-9_\-]+" placeholder="小写字母、数字、短横线或下划线"></label>
          <label>AppID<input v-model.trim="appid" required pattern="wx[a-fA-F0-9]{16}" placeholder="wx 开头，共 18 位"></label>
          <label>AppSecret<input type="password" v-model.trim="secret" required maxlength="128" autocomplete="new-password"></label>
          <button class="primary" :disabled="busy">保存并选用</button>
          <button type="button" :disabled="busy" @click="resetAccount">返回</button>
        </form>
        <form v-else-if="submitFor" class="row wrap check" @submit.prevent="runSubmit">
          <template v-if="wechatAccounts.length">
            <select aria-label="公众号账号" v-model="submitAccount"><option v-for="a in wechatAccounts" :key="a.id" :value="a.id">{{ a.id }} · {{ a.appid }}</option></select>
            <input aria-label="草稿标题" v-model="submitTitle" required maxlength="64" placeholder="草稿标题">
            <input hidden ref="coverPick" type="file" accept=".png,.jpg,.jpeg" @change="onCover">
            <button type="button" @click="coverPick?.click()"><Upload/> {{ cover ? cover.name : '选择封面' }}</button>
            <button class="primary" :disabled="busy || !cover || !submitTitle.trim()">创建草稿</button>
            <small>会在公众号后台新建一篇草稿并返回 media_id，不会群发。封面和正文配图会上传至微信。</small>
          </template>
          <small v-else>先添加公众号账号，再选择封面和标题。</small>
          <button type="button" :disabled="busy" @click="adding = true">添加公众号账号</button>
          <button type="button" @click="submitFor = undefined">取消</button>
        </form>
      </template>
      <template v-if="data.review">
        <section class="speech" v-if="data.speech">
          <strong>生成讲解视频</strong>
          <p v-if="data.speech.error" role="alert">{{data.speech.error}}</p>
          <template v-else>
            <p>{{ data.speech.provider }} · {{ data.speech.model }} · {{ data.speech.voice_id }}</p>
            <details v-if="data.speech.assets"><summary>{{data.speech.brand}} · 核对人物素材版本</summary>
              <div v-for="(hash,role) in data.speech.assets" :key="role">{{ ({logo:'标志',intro:'片头',outro:'片尾',portrait:'形象'} as Record<string,string>)[role]||role }} · {{hash.slice(0,12)}}</div>
            </details>
            <details><summary>核对讲解稿 · {{data.speech.lines.length}} 句 · {{data.speech.characters}} 字符</summary>
              <ol><li v-for="(line,i) in data.speech.lines" :key="i">{{line}}</li></ol>
            </details>
            <button class="primary" :disabled="busy" @click="narrate"><Film/>{{drafting?'正在合成配音和动画…':data.speech.resume?'继续原配音和样片制作':'使用人物音色生成样片'}}</button>
            <small v-if="data.speech.resume">将按 Auto 授权复用已保存的片段，剩余配音可能计费。</small>
            <small>自动使用人物标识、片头和片尾。视频单独审核。</small>
          </template>
        </section>
        <h4>{{interactive?'互动作品':'口播稿'}} · 第 {{ data.review.revision }} 版 <span :class="['badge', data.review.status]">{{readable(data.review.status)}}</span></h4>
        <p v-if="data.review.note" class="stop">退回理由：{{ data.review.note }}</p>
        <textarea v-if="mode==='revise'" maxlength="200000" v-model="body" rows="14" aria-label="修订口播稿"></textarea>
        <details v-else-if="interactive"><summary>核对作品源文件 · JSON</summary><pre>{{ data.review.body }}</pre></details>
        <ContentView v-else :text="data.review.body"/>
        <p v-if="interactive && data.review.status==='returned'">已退回。请回到发起对话说明修改要求，或上传修订后的作品源文件。</p>
        <p v-if="interactive && data.review.status==='accepted'">已通过审核，可下载互动网页。通过制作流程创建的作品也可回到制作记录生成交付文件。</p>
        <p v-if="mode==='revise'" class="hint">保存后生成新一版待审稿，与当前稿相同的内容会被拒绝。</p>
      </template>
      <div v-if="mode==='return'"><textarea v-model="note" rows="3" maxlength="2000" aria-label="退回理由" placeholder="说明哪些段落需要修改"></textarea></div>
      <div class="row actions">
        <template v-if="mode==='return'"><button class="primary" :disabled="busy || !note.trim()" @click="apply('return', { note }, '已退回，修订后重新审核。')">确认退回</button><button :disabled="busy" @click="mode=''">取消</button></template>
        <template v-else-if="mode==='revise'"><button class="primary" :disabled="busy || !body.trim()" @click="apply('revise', { body }, '已保存为新版待审稿。')">保存修订</button><button :disabled="busy" @click="mode=''; body = data.review?.body || ''">取消</button></template>
        <template v-else>
          <button v-if="can('accept')" class="primary" @click="accept">{{ interactive ? '通过作品审核' : data.review ? '接受口播稿' : '接受审核' }}</button>
          <button v-if="can('return')" @click="mode='return'">退回修改</button>
          <button v-if="can('revise')" @click="mode='revise'">直接修订</button>
          <button v-if="can('pause')" @click="apply('pause', {}, '已暂停。')">暂停</button>
          <button v-if="can('start')" class="primary" @click="startTask">确认并执行</button>
          <button v-if="can('recover')" @click="startTask">检查并恢复中断任务</button>
          <button v-if="can('resume')" class="primary" @click="apply('resume', {}, '已继续执行。')">继续执行</button>
          <button v-if="can('cancel')" class="plain" @click="cancel">取消任务</button>
        </template>
      </div>
      <details v-if="!mode" class="improve">
        <summary>成果不符合预期？调整数字人</summary>
        <div class="row">
          <button v-for="[page,text] in [['documents','补充资料'],['memories','记录偏好'],['growth','练习技能'],['人格','调整表达风格'],['素材','更换素材'],['能力','检查能力']]" :key="page" :disabled="busy" @click="emit('improve',page,task,data.task.title)">{{text}}</button>
        </div>
        <small>调整后可返回这项任务。已有成果会保留，需重新执行才会生成新内容。</small>
      </details>
      <details :open="!data.artifacts.length && !data.review"><summary>执行步骤与校验记录</summary>
      <ol class="steps-list">
        <li v-for="s in data.task.steps" :key="s.step_id"><code>{{ s.ordinal+1 }}</code><strong>{{ readable(s.kind) }}</strong><span :class="['badge', s.status]">{{readable(s.status)}}</span>
          <details v-if="summary(s.verify_result)||summary(s.output_refs)"><summary>查看步骤详情</summary><ContentView :text="JSON.stringify(s.verify_result||s.output_refs)"/></details>
          <template v-if="can('resolve') && ['pending', 'running', 'done'].includes(s.status)">
            <button v-if="s.status !== 'done'" :class="{ plain: s.status !== 'pending' }" @click="startResolve(s.step_id)">已在外部完成，补填证据</button>
            <button v-else class="plain" @click="startResolve(s.step_id)">修正证据引用</button>
            <button v-if="s.status !== 'done'" class="plain" @click="runReset(s.step_id)">未执行，允许重试</button>
          </template></li>
        <li v-if="resolveFor" class="check">
          <p class="hint">为步骤 <code>{{ resolveFor }}</code> 回填证据（JSON 对象，会写入 output_refs 并记入审计）。没有证据就不要放行；不确定请先去对应平台核实。</p>
          <textarea v-model="resolveRefs" rows="5" aria-label="回填证据 JSON"></textarea>
          <div class="row"><button class="primary" :disabled="busy" @click="runResolve">确认已执行并回填</button><button :disabled="busy" @click="resolveFor = ''">取消</button></div>
        </li>
        <li v-if="!data.task.steps.length" class="none">还没有步骤记录。</li>
      </ol></details>
    </template>
  </section>
</template>

<style scoped>
.task .improve{margin:12px 0;padding:12px 16px;border-radius:12px;background:#edf6f1}
.task .improve summary{color:var(--green);font-weight:600}
.improve .row{flex-wrap:wrap;margin:12px 0}

.delivery{border:1px solid var(--line);border-radius:14px;overflow:hidden;margin:16px 0;min-width:0}
.delivery>p{padding:18px}
.preview-bar{flex-wrap:wrap;gap:5px;padding:10px;background:#f4f7f6;border-bottom:1px solid var(--line)}
.preview-bar button{background:none;color:#546660;border:1px solid transparent;font-size:13px;padding:7px 10px;gap:6px}
.preview-bar button[aria-pressed=true]{background:white;border-color:var(--line);color:var(--green);box-shadow:0 1px 3px #2441320b}
.manuscript{max-height:47vh;overflow:auto;line-height:1.92;padding:24px max(5%,calc((100% - 740px)/2));background:white;overflow-wrap:anywhere}
.manuscript :deep(p){color:#35463f;font-size:15px}
.manuscript :deep(h2){margin-top:22px;font-size:19px}
.screen{background:#f4f7f6;display:grid;place-items:center}
.screen :is(iframe,video){width:100%;border:0}
.screen iframe{height:50vh}
.screen img{max-width:100%;max-height:50vh}
.screen audio{width:min(90%,540px);margin:48px auto}
.files{margin:14px 0}
.files summary{padding:6px 0}
.speech{padding:16px;background:#f1f7f5;border-radius:14px;margin:16px 0;overflow-wrap:anywhere}.speech details{margin:12px 0;line-height:1.8}.speech small{display:block;margin-top:8px}
.task .actions{gap:10px;flex-wrap:wrap}
@media(max-width:600px){
 .preview-bar button{padding:5px 7px}.preview-bar button svg{display:none}
 .manuscript{padding:16px;max-height:42vh}
 .task .artifacts li{gap:5px}
}
.task summary{cursor:pointer;font-size:13px;color:var(--muted)}
.task>.row,.task .artifacts li{flex-wrap:wrap}
.task .artifacts li span{min-width:80px}
.task video{max-height:56vh;background:#12231f;border-radius:12px}

.task { border-top: 1px solid var(--line); padding-top: 14px; margin-top: 18px }
.task h3 { margin: 0 }
.task h4 { margin: 18px 0 8px; display: flex; align-items: center; gap: 10px }
.stop, .goal { background: #fff; border-radius: 10px; padding: 10px 14px; font-size: 14px; margin: 12px 0 0 }
.goal { white-space: pre-wrap }
.steps-list { list-style: none; padding: 0; margin: 0; font-size: 14px }
.steps-list li { display: flex; gap: 12px; align-items: baseline; padding: 8px 0; border-bottom: 1px solid var(--line); flex-wrap: wrap }
.steps-list li.check { display: block; border: 1px dashed var(--line) }
.steps-list li.check textarea { width: 100%; margin: 6px 0 }
.steps-list .none { border: 0; color: #456459 }
.steps-list code { background: #fff; padding: 1px 6px; border-radius: 5px }
.steps-list small { color: #456459; overflow-wrap: anywhere }
.badge { font-size: 12px; padding: 1px 9px; border-radius: 999px; background: #e9efe9; color: #1a433a }
.badge.pending, .badge.returned { background: #fff1d6; color: #7a5200 }
.badge.running, .badge.review { background: #e3ecf7; color: #1f3f66 }
.badge.failed { background: #fde2df; color: #8a2a22 }
pre, textarea { background: #fff; white-space: pre-wrap; overflow-wrap: anywhere; font-size: 14px }
.actions { margin-top: 14px }
.hint { font-size: 13px; color: #456459; margin: 6px 0 0 }
.artifacts { list-style: none; padding: 0; margin: 0 0 14px; font-size: 14px }
.artifacts li { display: flex; gap: 10px; align-items: center; padding: 6px 0; border-bottom: 1px solid var(--line) }
.artifacts span { flex: 1; overflow-wrap: anywhere }
.check { margin: 0 0 14px; padding: 10px 12px; border: 1px dashed var(--line); border-radius: 12px }
.check small { flex-basis: 100%; color: #456459 }
.check input { flex: 1 1 140px; width: auto; min-width: 0 }
.report { max-height: 360px; overflow: auto; padding: 12px 16px; border-radius: 10px }
</style>
