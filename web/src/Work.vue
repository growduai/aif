<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { Paperclip, ArrowRight, ChevronLeft } from 'lucide-vue-next'
import { api, explain, type Model, type PersonCapability } from './api'
import { ask, label, stamp, type Board, type Route } from './work'
import Citations from './Citations.vue'
import TaskDetail from './TaskDetail.vue'
const task=ref(''), reviewing=ref(false)
const props=defineProps<{initial?:string;person:string;models:Model[];reload:()=>Promise<void>}>()
const emit=defineEmits<{selected:[id:string];improve:[page:string,id:string,title:string];busy:[boolean];capabilities:[]}>()
const base='people/'+props.person, url=base+'/work'
const busy=ref(false), error=ref(''), info=ref(''), board=ref<Board>()
const selected=ref(props.initial||''), job=computed(()=>board.value?.jobs.find(g=>g.id===selected.value))
const creating=ref(props.initial==='new'), objective=ref(''), source=ref(''), model=ref(props.models[0]?.id||''), mode=ref(props.models.length?'plan':'manual')
const operation=ref('text.word_count'), operations=ref<string[]>([]), advanced=ref(false)
const targets=ref('[{"operation":"text.word_count","kind":"document","json_keys":["words"]}]')
const interval=ref(3600), runs=ref(1), deadline=ref(''), parent=ref('')
const preview=ref<{route:Route[];available:number}>(), records=ref<{at:string;event:string;data:unknown}[]>([])
const ended=computed(()=>['completed','cancelled'].includes(job.value?.status||''))
const fresh=computed(()=>job.value&&!job.value.schedule&&!job.value.actions&&['pending','planned'].includes(job.value.status))
function select(id:string) {
  emit('selected',id);task.value='';selected.value=id; preview.value=undefined; records.value=[]; parent.value=''; deadline.value=''
  info.value=''; error.value=''; creating.value=false
}
let sequence=0
async function load(){
  const seq=++sequence
  const data=await api<Board>(url)
  if(seq!==sequence)return
  const previous=job.value
  board.value=data
  if(!creating.value&&!job.value&&data.jobs.length)select(data.jobs[0].id)
  if(previous&&previous.revision!==job.value?.revision){ preview.value=undefined; records.value=[] }
}
async function run(fn:()=>Promise<void>){
  if(busy.value)return
  busy.value=true; emit('busy',true); error.value=''; info.value=''
  try{await fn()}catch(e){error.value=explain(e)}
  finally{busy.value=false; emit('busy',false)}
}
let timer:number
onMounted(()=>{
  run(async()=>{
    await load()
    const caps=await api<PersonCapability[]>(base+'/capabilities')
    operations.value=[...new Set(['text.word_count','text.frequency',...caps.filter(c=>c.external&&c.ready&&c.loaded).flatMap(c=>c.operations)])]
  })
  timer=window.setInterval(()=>{if(!busy.value&&board.value?.running)load().catch(e=>error.value=explain(e))},5000)
})
onUnmounted(()=>window.clearInterval(timer))
const sourcePick=ref<HTMLInputElement>()
async function readSource(e:Event){
  const input=e.target as HTMLInputElement
  const file=input.files?.[0]
  input.value=''
  if(!file)return
  await run(async()=>{
    if(!/\.(md|txt)$/i.test(file.name)||file.size>56000)throw Error('请选择 14,000 字以内的 Markdown 或 TXT 文档。')
    const text=new TextDecoder('utf-8',{fatal:true}).decode(await file.arrayBuffer())
    if(!text.trim()||text.length>14000)throw Error('文档为空或超过 14,000 字，请粘贴需要处理的段落。')
    if(source.value.trim()&&!confirm('用文档内容替换已填写的原文？'))return
    source.value=text
  })
}
function create(){
  run(async()=>{
    let id:string
    if(mode.value==='manual'){
      const items=advanced.value?JSON.parse(targets.value):[{operation:operation.value,kind:'document'}]
      const response=await api<{id:string}>(url,{action:'create',source:source.value,spec:{objective:objective.value,targets:items,max_actions:16,max_retries:2}})
      id=response.id
    }else{
      if(!confirm('将目标、人格和相关记忆发送给所选模型。检索模式还会发送相关知识片段。继续吗？'))return
      id=(await ask(props.person,model.value,mode.value+' '+objective.value+'\n'+source.value)).goal
      await props.reload()
    }
    select(id); await load(); objective.value='';source.value=''
    info.value='目标已保存，请核对交付条件和能力路径。'
  })
}
function act(action:string,extra:object={}){
  const g=job.value
  const warning:Record<string,string>={
    run:'按当前交付条件执行，可能调用已授权的本地能力。继续吗？',
    cancel:'取消后无法恢复，已完成操作不会撤销。继续吗？',
    tick:'推进当前人物所有符合条件的到期目标，每次最多 8 项。继续吗？',
    start:'每 15 秒轮询一次已调度目标，关闭浏览器后仍会继续，直到停止或退出 AIF。继续吗？',
    schedule:'首轮立即到期，调度器可自动执行。确认安排？',
    after:'前置目标完成后允许自动执行一次。确认安排？',
    reflect:'将目标和最近的执行记录摘要发送给所选模型，继续吗？'
  }
  if(warning[action]&&!confirm(warning[action]))return
  run(async()=>{
    if(action==='history'){records.value=await api(url+'/'+g!.id);return}
    if(action==='reflect'){info.value=(await ask(props.person,model.value,'reflect '+g!.id)).advice;await props.reload();return}
    const result=await api<{route:Route[];available:number}>(url,{action,goal:g?.id,revision:g?.revision,...extra})
    if(action==='preview'){preview.value=result;return}
    await load()
    info.value=action==='tick'?(Array.isArray(result)&&result.length?'本轮处理 '+result.length+' 个目标':'本轮无到期目标变化'):'已更新'
  })
}
</script>
<template>
<section class="inner work surface">
  <div v-if="creating" class="arrange">
    <button class="plain" :disabled="busy" @click="select(job?.id||board?.jobs[0]?.id||'')"><ChevronLeft/>返回目标</button>
    <h2>安排工作</h2>
    <p>先说明想要的成果。确认计划后，数字人才会开始执行。</p>
  </div>
  <div v-else class="row wrap"><h2>{{reviewing?'引用复核':'工作目标'}}</h2><span class="spacer"></span><button @click="run(load)" :disabled="busy">刷新</button>
    <button :disabled="busy" @click="reviewing=!reviewing;creating=false;error='';info=''">{{reviewing?'返回工作':'引用复核'}}</button>
    <button v-if="!reviewing" class="primary" :disabled="busy" @click="creating=true;error='';info=''">新建目标</button></div>
  <p v-if="busy" role="status">正在处理，请稍候…</p>
  <p v-if="error" role="alert">{{ error }}</p><p v-if="info" role="status">{{info}}</p>
  <Citations v-if="reviewing" :key="person" :person="person" :models="models" @busy="v=>{busy=v;emit('busy',v)}"/>
  <fieldset :disabled="busy" v-else-if="board">
    <form v-if="creating" class="assignment" @submit.prevent="create">
      <label>工作目标<textarea required v-model.trim="objective" rows="2" maxlength="1000" placeholder="例如，整理这篇技术文章，列出关键结论和需要核实的事实。"></textarea></label>
      <div class="source-field">
        <div class="row"><label for="work-source">参考原文</label><span class="spacer"/>
          <input hidden ref="sourcePick" type="file" accept=".md,.txt" @change="readSource">
          <button type="button" class="plain" @click="sourcePick?.click()"><Paperclip/>从文档导入</button>
        </div>
        <textarea id="work-source" required v-model="source" rows="6" maxlength="14000" placeholder="粘贴要处理的内容，或导入 Markdown、TXT 文件。"></textarea>
        <small>{{source.length.toLocaleString()}} / 14,000</small>
      </div>
      <div class="strategy">
        <label>规划方式<select v-model="mode">
          <option value="plan" :disabled="!models.length">由模型制定计划</option>
          <option value="research" :disabled="!models.length">结合知识库制定计划</option>
          <option value="manual">自己指定操作</option>
        </select></label>
      <template v-if="mode==='manual'">
        <label class="row"><input type="checkbox" v-model="advanced">配置多步交付条件</label>
        <label v-if="advanced">交付清单 JSON<textarea rows="5" v-model="targets"></textarea></label>
        <label v-else>操作<select v-model="operation"><option v-for="op in operations" :key="op">{{op}}</option></select></label>
        <small>文本统计可能需要先安装候选能力。保存后可预估实际路径。</small>
      </template>
      <label v-else>规划模型<select v-model="model" required><option value="">选择已配置的模型</option><option v-for="m in models" :key="m.id" :value="m.id">{{m.id}} · {{m.model}}</option></select></label>
      </div>
      <div class="row submit-job">
        <small>{{mode==='manual'?'保存后可预估执行步骤。':'发送给模型前，会请你确认。'}}</small>
        <button class="primary" :disabled="!objective||!source.trim()|| (mode!=='manual'&&!model)">{{mode==='manual'?'保存目标':'生成计划'}}<ArrowRight/></button>
      </div>
    </form>
    <template v-else>
      <div class="row wrap summary"><strong>{{board.jobs.length}} 个目标</strong><span>{{board.agenda.length}} 项待关注</span><span>{{board.running?'自动轮询中':'本机轮询已停止'}}</span></div>
      <details><summary>调度与运行监控</summary>
        <p>上次轮询 {{stamp(board.health.last_poll)}} · 累计 {{board.health.polls}} 次 · 推进 {{board.health.advanced}} 次 · 异常 {{board.health.errors}} 次</p>
        <p v-if="board.error" role="alert">{{board.error}}</p>
        <div class="row wrap"><button @click="act('tick')">轮询一次</button><button @click="act(board.running?'stop':'start')">{{board.running?'停止自动轮询':'启动自动轮询'}}</button></div>
        <small>仅管理本机 AIF 进程。停止后当前轮次仍可完成，重启服务需重新启用。</small>
      </details>
      <details v-if="board.agenda.length"><summary>待办与提醒</summary>
        <button class="plain" v-for="item in board.agenda" :key="item.goal" @click="select(item.goal)">{{label(item.reason)}} · {{item.objective}}</button>
      </details>
      <label v-if="board.jobs.length">当前目标<select :value="selected" @change="select(($event.target as HTMLSelectElement).value)">
        <option v-for="g in board.jobs" :key="g.id" :value="g.id">{{label(g.status)}} · {{g.spec.objective}} · {{g.id.slice(-6)}}</option>
      </select></label>
      <p v-else>还没有工作目标。可以指定操作，也可以让模型先拆解交付条件。</p>
      <article v-if="job" :key="job.id">
        <h3>{{job.spec.objective}}</h3>
        <span class="pill ok">{{label(job.status)}}</span>
        <p>行动 {{job.actions}} / {{job.spec.max_actions}} · 重试 {{job.retries}} / {{job.spec.max_retries}} · 已验收 {{job.cursor}} 步</p>
        <p v-if="job.reason" role="alert">{{job.reason}}</p>
        <p v-if="job.spec.targets.every(t=>/^(stats\.|text\.(word_count|frequency)$)/.test(t.operation||''))" class="warning">此计划仅做文本统计。需要核对源码行号时，请选择「引用复核」。</p>
        <strong>交付条件</strong>
        <ol><li v-for="(t,i) in job.spec.targets" :key="i">{{t.operation||t.kind}} · {{t.input_from!=null?'使用第 '+(t.input_from+1)+' 项':'使用原文'}}
          <span v-if="t.fallback"> · 不足 {{t.fallback.below_bytes}} 字节时使用第 {{t.fallback.from+1}} 项</span>
          <small v-if="t.json_keys?.length">字段 {{t.json_keys.join('、')}}</small><small v-if="t.contains?.length">须含 {{t.contains.join('、')}}</small>
        </li></ol>
        <div class="row wrap">
          <button v-if="['pending','planned','blocked'].includes(job.status)&&!job.task_id" @click="act('preview')">预估路径</button>
          <button class="primary" v-if="['pending','planned','running','waiting','verifying','failed'].includes(job.status)" @click="act('run')">确认执行</button>
          <button v-if="!ended&&job.status!=='paused'" @click="act('pause')">暂停</button>
          <button v-if="['paused','blocked'].includes(job.status)" @click="act('resume')">恢复</button>
          <button v-if="!ended" @click="act('cancel')">取消目标</button>
          <button @click="act('history')">查看历史</button>
          <button @click="emit('capabilities')">检查能力</button>
        </div>
        <p v-if="preview">预计 {{preview.route.length}} 步，剩余 {{preview.available}} 步 {{preview.route.length>preview.available?' · 预算不足':''}}</p>
        <ol><li v-for="(r,i) in preview?.route||job.plan" :key="i">{{r.provider}} · {{r.operation}} · {{r.input}} → {{r.output}}</li></ol>
        <details v-for="e in records" :key="e.at+e.event"><summary>{{e.at}} · {{e.event}}</summary><pre>{{JSON.stringify(e.data,null,2)}}</pre></details>
        <p v-for="c in job.candidates" :key="c.id">待审核能力 {{c.id}} · {{c.path}}。请在能力市场核对后安装授权。</p>
        <button v-if="job.task_id" @click="task=job.task_id">查看关联任务与审核</button>
        <details v-for="e in job.evidence" :key="e.task"><summary>验收通过 · {{e.operation}} · {{e.bytes}} 字节</summary>{{e.path}}<br>{{e.sha256}}<button @click="task=e.task">查看任务产物</button></details>
        <p v-if="job.schedule">剩余 {{job.schedule.remaining}} 轮 · {{job.schedule.after?'等待前置目标 '+job.schedule.after:'间隔 '+job.schedule.interval_seconds+' 秒'}} · 到期 {{stamp(job.schedule.next_due)}}</p>
        <p v-if="job.spec.deadline">截止 {{stamp(job.spec.deadline)}}</p>
        <details v-if="!ended"><summary>计划时间与触发条件</summary>
          <form v-if="fresh" @submit.prevent="act('schedule',{interval,runs})"><label>间隔秒数<input type="number" min="1" max="31536000" required v-model.number="interval"></label><label>总轮数<input type="number" min="1" max="365" required v-model.number="runs"></label><button>设置周期</button></form>
          <form v-if="fresh" @submit.prevent="act('after',{parent})"><label>前置目标<select required v-model="parent"><option value="">选择前置目标</option><option v-for="g in board.jobs.filter(x=>x.id!==selected&&x.status!=='cancelled')" :key="g.id" :value="g.id">{{g.spec.objective}}</option></select></label><button>完成后执行</button></form>
          <form @submit.prevent="act('deadline',{deadline:Math.floor(new Date(deadline).getTime()/1000)})"><label>截止时间<input type="datetime-local" required v-model="deadline"></label><button>设置或提前截止</button></form>
        </details>
        <div class="row wrap" v-if="job.status==='completed'"><strong>本次结果</strong><button @click="act('useful')">{{job.feedback===true?'✓ ':''}}有用</button><button @click="act('unhelpful')">{{job.feedback===false?'✓ ':''}}无用</button></div>
        <details><summary>模型复盘</summary><select v-model="model" aria-label="复盘模型"><option value="">选择模型</option><option v-for="m in models" :key="m.id" :value="m.id">{{m.id}}</option></select><button :disabled="!model" @click="act('reflect')">生成建议</button></details>
      </article>
      <details><summary>工作经验与能力表现</summary>
        <p v-if="!board.lessons.length">暂无可复用的已验收经验。</p>
        <p v-for="(l,i) in board.lessons" :key="i">{{l.operations.join(' → ')}} · 质量 {{l.quality}} 分 · 首次通过 {{l.first_pass}} / {{l.verified_goals}} · {{l.rated}} 次评价</p>
        <small v-for="(e,i) in board.experience" :key="i">{{e.provider}} · {{e.operation}} · 通过 {{e.verified}} / 拒绝 {{e.rejected}}</small>
      </details>
    </template>
  </fieldset>
  <TaskDetail @improve="(page,id,title)=>emit('improve',page,id,title)" v-if="task" :key="task" :person="person" :task="task" @busy="v=>{busy=v;emit('busy',v)}" @close="task=''" @open="task=$event" @changed="load"/>
</section>
</template>
<style scoped>
.warning{background:#fff3d9;color:#785416;padding:12px;border-radius:10px}.work{overflow-wrap:anywhere;padding:24px}.work h2{font-size:20px;margin:0}.work form{max-width:760px;margin:18px auto}.work article{padding:18px;background:#f6f9f7;border-radius:14px}.work select{max-width:100%}.work p{margin:10px 0}.work article>.row{margin:14px 0}.work label{min-width:0}.wrap{flex-wrap:wrap}.summary{justify-content:space-between;color:var(--green);padding:14px 0}
fieldset{border:0;padding:0;min-width:0}details{padding:12px 0;border-top:1px solid var(--line)}
label,form,article{display:block;margin:16px 0}li{margin:9px 0}pre,[role=status]{white-space:pre-wrap}
input[type=checkbox]{width:auto}small{margin:6px 0}summary{cursor:pointer}
.arrange,.work .assignment{max-width:760px;margin:0 auto}
.arrange .plain{padding-left:0;margin-bottom:12px}
.work .assignment{display:grid;gap:20px;margin-top:24px;grid-template-columns:minmax(0,1fr)}
.assignment label{display:grid;font-size:14px;font-weight:600;gap:8px;margin:0}
.assignment textarea,.assignment select{font-size:14px;line-height:1.75;font-weight:400}
.source-field small{justify-content:flex-end}
.strategy{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px;padding:16px;background:#f5f8f6;border-radius:14px}
.strategy .row{display:flex;align-self:end}
.strategy small,.strategy label:nth-child(n+3){grid-column:1/-1}
.submit-job{justify-content:space-between}
@media(max-width:640px){.strategy{grid-template-columns:minmax(0,1fr)}.work{padding:16px}.submit-job button{width:100%}}
</style>
