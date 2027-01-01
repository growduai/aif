<script setup lang="ts">
import {taskName,readable} from './readable'
import {Play, Film, ArrowUpRight, ListChecks} from 'lucide-vue-next'
import {computed,nextTick,onMounted,onUnmounted,ref} from 'vue'
import {request,api,date,explain,stateLabel,type Message,type TaskDetail} from './api'
import {label} from './work'
const props=defineProps<{person:string;cid:string;messages:Message[]}>()
const emit=defineEmits<{go:[page:string,id:string];loaded:[];investigate:[question:string,terms:string[]];check:[task:string,title:string,revision:number,sha256:string];revise:[id:string,title:string,note:string]}>()
type Item={id:string;seq:number|null;title:string;state:string;events:{event:string;state:string;at:string}[]}
type Task=Item & {at:string;origin:{kind:string|null;version:string|null;goal_revision:number|null;model:string|null;profile:string|null};display_state:string;parent:string|null;goal:string|null;files:{step:string;index:number;name:string;kind:string}[];reviews:{revision:number;status:string;note:string}[]}
type Progress={question:string;steps:{query:string;hits:number}[]}
const missing=(p:Progress)=>p.steps.filter(s=>!s.hits).map(s=>s.query)
type Plan={turn:number;expected:string[];source_recorded:number;proposal_task:string|null;proposal_state:string|null;proposal_review:string|null;video_delivery_recorded:number}
type Trace={plans?:Plan[];tasks:Task[];goals:Item[];calls:{progress?:Progress|null;seq:number;tool:string;state:string;at:string}[]}
const data=ref<Trace>(),error=ref('')
const feedback=ref(''),saving=ref(false)
async function inspect(t:Task){
  if(saving.value)return
  saving.value=true
  try{
    const detail=await api<TaskDetail>('people/'+props.person+'/tasks/'+t.id)
    if(!active)return
    const r=detail.review
    if(!detail.verified||detail.conversation!==props.cid||r?.status!=='pending'||!r.body){
      feedback.value='作品已变化或无法校验，请打开任务查看。'
      return
    }
    if(new TextEncoder().encode(r.body).length>16384){
      feedback.value='正文超过 16 KiB，请打开作品人工审核。'
      return
    }
    emit('check',t.id,taskName(t.title),r.revision,r.sha256)
  }catch(e){feedback.value=explain(e)}
  finally{saving.value=false}
}
const excerpts=ref<Record<string,string>>({})
async function remember(task:string,revision:number){
  if(saving.value)return
  saving.value=true
  try{
    await api('people/'+props.person+'/memories',{action:'from_review',task,revision,excerpt:excerpts.value[task+':'+revision]})
    feedback.value='已加入记忆候选，请到学习和记忆确认。'
  }catch(e){feedback.value=explain(e)}
  finally{saving.value=false}
}
let active=true,loading=false,timer:number
async function load(){
  if(loading||document.hidden)return
  loading=true
  try{
    const next=await api<Trace>('people/'+props.person+'/conversations/'+props.cid+'/work')
    if(!active)return
    const first=!data.value
    data.value=next
    if(first)await nextTick(()=>emit('loaded'))
    error.value=''
  }catch(e){error.value=explain(e)}
  finally{loading=false}
}
onMounted(()=>{
  load()
  document.addEventListener('visibilitychange',load)
  timer=window.setInterval(()=>{if(data.value?.tasks.some(t=>['Running','ReviewRequired','Planned','Paused','NeedsHuman'].includes(t.state))||data.value?.goals.length)load()},15000)
})
onUnmounted(()=>{active=false;clearInterval(timer);document.removeEventListener('visibilitychange',load)})
function source(item:Pick<Item,"seq">){
  const msg=props.messages.find(m=>m.seq===item.seq)
  return msg?(msg.role==='user'?'需求 · ':'回复 · ')+msg.content.slice(0,56):'独立工作'
}
function parent(t:Task){
  return data.value?.tasks.find(row=>row.id===t.parent)?.title||data.value?.goals.find(row=>row.id===t.goal)?.title
}
const sources:Record<string,string>={conversation:'对话需求',manual:'独立工作',reply:'从回复创建',task:'任务派生',goal:'目标派发'}
const names:Record<string,string>={'production.create':'制作视频',snapshot:'迁移时状态',task:'任务',ok:'成功',error:'失败',pending:'待审核',accepted:'已通过',rejected:'已退回','capability.gap':'说明能力缺口','capability.list':'查询能力','capability.propose':'提交扩展提案','capability.revise':'提交修订提案','knowledge.propose':'提交判断候选','knowledge.search':'检索知识','knowledge.investigate':'补查依据','draft.create':'创建文档草稿','document.read_revision':'读取文档版本'}
const name=(s:string)=>names[s]||readable(stateLabel(s))

const films=computed(()=>data.value?.tasks.filter(t=>t.state==='Completed' && t.files.some(f=>f.kind==='video')).reverse()||[])
const pending=computed(()=>data.value?.tasks.filter(t=>['ReviewRequired','NeedsHuman','Planned','Failed','Paused'].includes(t.state)).reverse()||[])
const selected=ref(''),url=ref(''),playing=ref(false),failure=ref('')
const film=computed(()=>films.value.find(t=>t.id===selected.value)||films.value[0])
function closePlayer(){
  if(url.value)URL.revokeObjectURL(url.value)
  url.value='';failure.value=''
}
onUnmounted(closePlayer)
async function play(t:Task){
  if(playing.value)return
  selected.value=t.id
  closePlayer()
  playing.value=true
  try{
    const file=t.files.find(f=>f.kind==='video')!
    const blob=await (await request('people/'+props.person+'/tasks/'+t.id+'/artifacts/'+file.step+'/'+file.index)).blob()
    if(active)url.value=URL.createObjectURL(blob.slice(0,blob.size,'video/mp4'))
  }catch(e){failure.value=explain(e)}
  finally{playing.value=false}
}
</script>
<template>
  <button v-if="error" @click="load">{{error}} · 重试加载工作记录</button>
  <section class="trace" v-if="data&&(data.tasks.length||data.calls.length||data.goals.length)" aria-label="本次对话的工作">
    <div class="todo" v-for="item in pending" :key="item.id">
      <div><small>{{stateLabel(item.display_state)}}</small><br><b>{{taskName(item.title)}}</b></div>
      <button @click="emit('go','记录',item.id)">{{item.state==='ReviewRequired'?'查看并审核':'处理任务'}} <ArrowUpRight :size="16"/></button>
    </div>
    <section v-if="film" class="result">
      <div class="film-row">
        <span class="icon"><Film :size="23"/></span>
        <div class="film-title"><small>{{film.id===films[0].id?'最新成片':'历史成片'}} · {{date(film.at)}}</small>
        <strong>{{taskName(film.title).replace(/ · 讲解视频$/,'')}}</strong></div>
        <button v-if="!url" class="primary" :disabled="playing" @click="play(film)"><Play :size="16" fill="currentColor"/>{{playing?'加载中…':'播放成片'}}</button>
        <button v-else @click="closePlayer">收起视频</button>
      </div>
      <video v-if="url" :src="url" controls autoplay playsinline @error="failure='无法播放，请在详情中下载。'" @loadedmetadata="emit('loaded')"/>
      <p v-if="failure" role="alert">{{failure}}</p>
      <div class="film-foot">
        <select v-if="films.length>1" aria-label="选择会话成片" :disabled="playing" :value="film.id" @change="closePlayer();selected=($event.target as HTMLSelectElement).value">
          <option v-for="(v,i) in films" :key="v.id" :value="v.id">第 {{films.length-i}} 条 · {{date(v.at)}}{{i===0?" · 最新":""}}</option>
        </select>
        <button @click="emit('go','记录',film.id)">详情与下载 <ArrowUpRight :size="16"/></button>
      </div>
    </section>
    <article v-for="plan in data.plans?.filter(p=>p.expected.includes('interactive_html'))" :key="'plan'+plan.turn">
      <small>{{source({seq:plan.turn})}}</small>
      <b>文章 · {{plan.source_recorded?'已保存':'未找到原稿'}}</b>
      <span>互动提案 · {{plan.proposal_review==='returned'?'已退回':plan.proposal_review==='accepted'?'审核通过':plan.proposal_state?stateLabel(plan.proposal_state):'尚未关联任务'}}</span>
      <span>视频 · {{plan.video_delivery_recorded?'已有交付记录':'尚未确认交付'}}</span>
      <button v-if="plan.proposal_task" @click="emit('go','记录',plan.proposal_task)">查看互动任务</button>
    </article>
    <p role="status" v-if="feedback">{{feedback}}</p>
    <small v-if="!data.tasks.length && data.calls.some(c=>c.tool==='draft.create' && c.state==='ok')">已创建草稿，本会话暂无扩展任务记录。</small>
    <template v-for="(call,i) in data.calls" :key="'progress'+i">
      <article v-if="call.progress">
        <small>补查依据 · {{date(call.at)}}</small>
        <strong>{{call.progress.question}}</strong>
        <div v-for="step in call.progress.steps" :key="step.query">{{step.query}} · {{step.hits?'找到 '+step.hits+' 条线索':'未找到可用线索'}}</div>
        <small>线索仍需核对原文。补充或同步资料后可以继续查找。</small>
        <button v-if="missing(call.progress).length" @click="emit('investigate',call.progress.question,missing(call.progress))">继续补查未命中项</button>
      </article>
    </template>
    <details class="history" :open="!film && !pending.length">
      <summary><ListChecks :size="18"/>工作过程 · {{data.tasks.length}} 项任务</summary>
    <details v-if="data.calls.length"><summary>工具调用 · {{data.calls.length}}</summary>
      <div v-for="(c,i) in data.calls" :key="i">{{date(c.at)}} · {{name(c.tool)}} · {{name(c.state)}}</div>
    </details>
    <article v-for="g in data.goals" :key="g.id">
      <small>{{source(g)}}</small>
      <b>{{g.title}} · {{label(g.state)}}</b>
      <details><summary>目标历程</summary><div v-for="(e,i) in g.events" :key="i">{{date(e.at)}} · {{readable(e.event)}} · {{label(e.state)}}</div></details>
      <button @click="emit('go','目标',g.id)">查看目标</button>
    </article>
    <article v-for="t in data.tasks" :key="t.id">
      <small>{{parent(t)?'来自 · '+taskName(parent(t)||''):source(t)}}</small>
      <b>{{taskName(t.title)}} · {{t.display_state==='Returned'?'已退回，等待修改':stateLabel(t.display_state)}}</b>
      <button v-if="t.display_state==='ReviewRequired' && t.reviews.at(-1)?.status==='pending'" :disabled="saving" @click="inspect(t)">让数字人自检</button>
      <div v-if="t.display_state==='Returned'" class="revision-note">
        <p>退回意见 · {{t.reviews.at(-1)?.note}}</p>
        <button @click="emit('revise',t.id,taskName(t.title),t.reviews.at(-1)?.note||'')">带入对话修改</button>
      </div>
      <details v-if="t.origin?.kind"><summary>查看工作来源</summary>
        <div>{{sources[t.origin.kind]}} · {{date(t.at)}}</div>
        <div v-if="t.origin.model">发起对话模型 · {{t.origin.model}}（{{t.origin.profile}}）</div>
        <div v-if="t.origin.version">创建时人物版本 · {{t.origin.version}}</div>
        <div v-if="t.origin.goal_revision">派发时目标版本 · {{t.origin.goal_revision}}</div>
      </details>
      <details><summary>执行与审核 · {{t.events.length}} 条记录</summary>
        <div v-for="(e,i) in t.events" :key="i">{{date(e.at)}} · {{name(e.event).replace('step:','步骤 ').replace('review:','审核 #')}} · {{name(e.state)}}</div>
        <div v-for="r in t.reviews" :key="r.revision">第 {{r.revision}} 版 · {{name(r.status)}} {{r.note}}
          <details v-if="r.status==='returned' && r.note">
            <summary>从这条反馈创建偏好</summary>
            <label>对应原文（可选）
              <textarea v-model="excerpts[t.id+':'+r.revision]" maxlength="500" rows="2" placeholder="粘贴该版本中唯一的一段原文，留空则引用整版"></textarea>
            </label>
            <button :disabled="saving" @click="remember(t.id,r.revision)">加入待确认偏好</button>
          </details>
        </div>
      </details>
      <small v-if="t.files.length">产物 · {{t.files.map(f=>f.name||f.kind).join('、')}}</small>
      <button @click="emit('go','记录',t.id)">{{t.state==='Completed' && t.files.some(f=>f.kind==='video')?'查看成片':t.display_state==='Returned'?'查看退回意见':t.state==='ReviewRequired'?'查看并审核':t.state==='Planned'?'查看待确认任务':'查看任务与产物'}}</button>
    </article>
    </details>
  </section>
</template>
<style scoped>
.trace,article{display:grid;gap:10px;min-width:0;overflow-wrap:anywhere}
.trace{margin:20px auto;width:min(100%,740px);font-size:14px}
article{padding:16px;border:1px solid #81999650;border-radius:16px;background:#699d920a}
summary,small{opacity:.8;line-height:1.6}
summary{cursor:pointer}
button{justify-self:start}
details div{font-size:13px;padding:5px 10px;border-left:2px solid #699d9266}
.result{border:1px solid #94bfb3;border-radius:20px;background:linear-gradient(125deg,#edf9f3,#f7fbfc);padding:20px;box-shadow:0 5px 14px #15473c09;color:#173e37}
.film-row,.film-foot,.todo{display:flex;align-items:center;gap:14px;flex-wrap:wrap}
.film-title{flex:1;min-width:130px}
.film-title strong{display:block;font-size:1.18rem}
.icon{background:#d4efe3;display:grid;place-items:center;width:48px;height:48px;border-radius:15px;color:#116957}
.film-foot{margin-top:16px;padding-top:12px;border-top:1px solid #add2c585;justify-content:space-between}
.film-foot select{width:min(100%,330px);font-size:.93rem;padding:7px;border-radius:10px;background:#ffffffb0;color:#23594d}
.film-foot button{margin-left:auto;background:none;color:#135e51;border:none}
.result button,.todo button,.history>summary{display:flex;align-items:center;gap:7px}
.result video{display:block;width:100%;max-height:42vh;margin-top:16px;border-radius:12px;background:#10221f}
.todo{justify-content:space-between;background:#fffaed;border:1px solid #ecdbac;border-radius:16px;padding:16px;color:#664a17}
.history>summary{padding:10px 2px;color:#445f59;opacity:1}
.history>summary:after{content:'展开';margin-left:auto;font-size:.9rem}
.history[open]>summary:after{content:'收起'}
.history article{margin-top:10px}
@media(max-width:560px){.result{padding:14px}.icon{display:none}.film-row,.film-foot{gap:8px}.film-foot select{max-width:100%}}
</style>
