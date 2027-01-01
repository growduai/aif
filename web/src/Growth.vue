<script setup lang="ts">
import { BookOpen, Brain, GraduationCap, Upload } from 'lucide-vue-next'
import { computed, onMounted, ref, toRefs } from 'vue'
import { api, date, explain } from './api'
const props = defineProps<{person:string;draft:{content:string;goal:string;name:string}}>()
const emit = defineEmits<{conversation:[id:string];busy:[value:boolean]}>()
const base = 'people/' + props.person + '/'
const sections = {documents:'知识库', memories:'长期记忆', growth:'学习记录'}
const icons={documents:BookOpen,memories:Brain,growth:GraduationCap}
const hints={documents:'缺少资料，补充参考文档',memories:'反复纠正，记住事实和偏好',growth:'表现不稳，练习并评测技能'}
const memorySearch=ref('')
const picker=ref<HTMLInputElement>()
type Panel = keyof typeof sections
type Entry = {content:string;category:string;source_refs?:{source?:string;revision?:number;conversation?:string;anchor?:{text:string;line:number}}[];scope?:{conversation?:string;project?:string;one_off?:boolean}}
type Memories = {pending:(Entry & {candidate_id:string; created_at:string})[];active:(Entry & {memory_id:string})[]}
const filteredMemories=computed(()=>memories.value.active.filter(m=>(m.content+' '+(labels[m.category]||m.category)).toLowerCase().includes(memorySearch.value.toLowerCase().trim())))
const panel = defineModel<Panel>('panel',{default:'documents'})
const busy = ref(false), error = ref(''), notice = ref('')
const docs = ref<{document_id:string;rel_path:string;current_revision:number}[]>([])
const hits = ref<{source_id:string;chunk_id:string;text:string;heading_path:string}[]>([])
const query = ref(''), category = ref('preference')
const memories = ref<Memories>({pending:[],active:[]})
const history = ref<{skills:[string,string,string,string,string|null][];activities:[string,string,string][]}>({skills:[],activities:[]})
const labels:Record<string,string> = {fact:'事实',preference:'偏好',rule:'规则',planned:'计划中',in_progress:'学习中',applied:'已应用',rejected:'已退回',cancelled:'已取消',learning:'学习中',practicing:'练习中',mastered:'已掌握',paused:'已暂停'}
async function run(fn:()=>Promise<void>) {
  if (busy.value) return
  error.value = notice.value = ''
  busy.value = true; emit('busy', true)
  try { await fn() } catch(e) { error.value = explain(e) }
  finally { busy.value = false; emit('busy',false) }
}
type Claim={id:string;conversation:string;statement:string;stale:number;evidence:{path:string;commit:string;revision:number;relation:string;anchor:{line:number;text:string}}[]}
const claims=ref<Claim[]>([])
type Source={id:string;repo:string;path:string;revision:number;head:string;share:number}
const sources=ref<Source[]>([]),repo=ref(''),sourcePath=ref(''),share=ref(false)
function changeSource(action:string,id?:string){
  if(action==='revoke'&&!confirm('移除本地缓存及引用它的整条判断候选，并停止后续检索？已有会话记录将保留。'))return
  run(async()=>{
    sources.value=await api<Source[]>(base+'sources',action==='bind'?{action,repo:repo.value,path:sourcePath.value,share:share.value}:{action,id})
    hits.value=[]
    claims.value=[]
    claims.value=await api(base+'claims')
    if(action==='bind'){sourcePath.value='';share.value=false}
    notice.value=action==='sync'?'已核对当前提交':action==='bind'?'来源已添加':'已停止检索该来源'
  })
}
function open(key:Panel) {
  panel.value = key
  run(async ()=>{
    if(key==='documents'){docs.value=await api(base+key);sources.value=await api(base+'sources');claims.value=await api(base+'claims')}
    if(key==='memories') memories.value = await api(base+key)
    if(key==='growth') {
      history.value = await api(base+key)
      docs.value = await api(base+'documents')
    }
  })
}
const {name,goal,content}=toRefs(props.draft)
const inputs = ref<Record<string,{doc:string;required:string}>>({})
type Report = {verdict:string;failures:string[];eval_run_id:string;doc:string}
const reports = ref<Record<string,Report>>({})
function learn(action:string,skill='') {
  const form = inputs.value[skill]
  const report = reports.value[skill]
  if(action==='master' && !window.confirm('已人工核对文档质量，确认掌握这项技能？')) return
  run(async ()=>{
    const result = await api<Report>(base+'growth',{action,skill,name:name.value,goal:goal.value,
      document:form?.doc, required:form?.required || '',run:report?.eval_run_id,confirm:action==='master'})
    if(action==='start') name.value = goal.value = ''
    if(action==='evaluate') reports.value[skill] = {...result,doc:form.doc}
    history.value = await api(base+'growth')
  })
}
function begin(skill:string) {
  inputs.value[skill] = {doc:'',required:''}
  delete reports.value[skill]
}
onMounted(()=>open(panel.value))
function upload(event:Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return
  run(async ()=>{
    if(file.size>2000000) throw Error('请选择不超过 2 MB 的文件。')
    const content = new TextDecoder('utf-8',{fatal:true}).decode(await file.arrayBuffer())
    const result = await api<{chunks:number}>(base+'documents',{name:file.name,content})
    hits.value = []
    docs.value = await api(base+'documents')
    notice.value = '已导入 '+file.name+'，建立 '+result.chunks+' 个检索片段。'
  })
}
function search(){
  run(async ()=>{
    hits.value = []
    hits.value = await api(base+'documents/search',{query:query.value})
    notice.value = hits.value.length ? '显示前 '+hits.value.length+' 个匹配片段' : '没有匹配片段，请换一个关键词。'
  })
}
function decide(payload:Record<string,string|boolean>){
  if(payload.action==='expire' && !window.confirm('停止在后续对话中使用这条记忆？历史记录仍会保留。')) return
  run(async ()=>{
    await api(base+'memories',payload)
    if(payload.action==='propose') content.value = ''
    memories.value = await api(base+'memories')
    notice.value = payload.action==='propose'?'已加入待确认列表。':'记忆已更新。'
  })
}
</script>
<template>
<section class="inner growth">
  <div class="paths">
    <button v-for="(label,k) in sections" :key="k" :aria-pressed="panel===k" :disabled="busy" @click="open(k)">
      <span class="glyph" :class="k==='growth'?'orange':k==='memories'?'violet':'blue'"><component :is="icons[k]"/></span>
      <span>{{label}}<small>{{hints[k]}}</small></span>
    </button>
  </div>
  <p v-if="error" role="alert">{{ error }}</p><p v-if="notice" role="status">{{ notice }}</p>
  <fieldset :disabled="busy">
    <template v-if="panel==='documents'">
      <div class="surface flow">
        <div class="row"><h3>知识库</h3><span class="pill">{{docs.length}} 份文档</span><span class="spacer"/>
          <input hidden ref="picker" type="file" accept=".md,.txt" @change="upload">
          <button class="primary" @click="picker?.click()"><Upload/>导入资料</button>
        </div>
        <small>支持 UTF-8 编码的 Markdown 和 TXT 文档，最多 50 万字、2 MB。</small>
        <form class="row" @submit.prevent="search"><input aria-label="搜索知识库" v-model.trim="query" placeholder="输入关键词查找原文" maxlength="200" @input="hits=[];notice=''"><button :disabled="!query">搜索</button></form>
      </div>
      <div class="surface">
      <section v-if="claims.length" class="flow">
        <h3>待复核的判断</h3>
        <small>显示最近 50 条。系统已核对原文位置，判断和证据关系由模型提出。</small>
        <article v-for="c in claims" :key="c.id" style="overflow-wrap:anywhere">
          <strong>{{c.stale?'来源已更新，请重新核对':'待复核'}}</strong>
          <p>{{c.statement}}</p>
          <details v-for="(e,i) in c.evidence" :key="i">
            <summary>{{e.relation==='supports'?'支持材料':'反证'}} · {{e.path}} · 第 {{e.anchor.line}} 行</summary>
            <blockquote style="white-space:pre-wrap">{{e.anchor.text}}</blockquote>
            <small>文件版本 {{e.revision}} · Git {{e.commit}}</small>
          </details>
          <button @click="emit('conversation',c.conversation)">回到原对话</button>
        </article>
      </section>
      <h3>持续学习来源 · {{sources.length}}</h3>
      <details><summary>添加本地 Git 文件</summary>
        <form class="flow" @submit.prevent="changeSource('bind')">
          <label>本地仓库绝对路径<input required v-model.trim="repo" placeholder="/path/to/repository"></label>
          <label>仓库内文件<input required v-model.trim="sourcePath" placeholder="src/backend/example.c"></label>
          <small>只读取当前提交中的单个 md、txt、c、h 或 rs 文件，限 1 MiB。点击同步才会更新。</small>
          <label><input type="checkbox" v-model="share">允许向对话与研究模型发送命中片段及相对路径</label>
          <button :disabled="busy">添加来源</button>
        </form>
      </details>
      <article v-for="s in sources" :key="s.id" style="overflow-wrap:anywhere">
        <b>{{s.path}}</b><small>{{s.repo}} · 版本 {{s.revision}} · {{s.head.slice(0,12)}} · {{s.share?'允许模型检索':'仅本地搜索'}}</small>
        <button :disabled="busy" @click="changeSource('sync',s.id)">同步</button>
        <button :disabled="busy" @click="changeSource('revoke',s.id)">移除来源</button>
      </article>
      <p v-if="!docs.length&&!sources.length&&!busy">还没有资料。可先导入一篇审核过的文章。</p>
      <article v-for="h in hits" :key="h.source_id+h.chunk_id"><small>{{ docs.find(d=>d.document_id===h.source_id)?.rel_path || h.source_id }} · {{ h.heading_path }}</small>{{ h.text }}</article>
      <details v-if="docs.length" open><summary>文档列表</summary><article v-for="d in docs" :key="d.document_id">{{ d.rel_path }} · 版本 {{ d.current_revision }}</article></details>
      </div>
    </template>
    <template v-else-if="panel==='memories'">
      <div v-if="memories.pending.length" class="surface pending-memory">
      <h3>待确认 · {{ memories.pending.length }}</h3>
      <article v-for="m in memories.pending" :key="m.candidate_id">
        <small>{{ labels[m.category]||m.category }} · {{ date(m.created_at) }}</small>{{ m.content }}
        <div class="row"><template v-if="m.category!=='rule'">
          <template v-if="m.source_refs?.[0]?.source==='task.review'">
            <small>审核反馈 · 第 {{m.source_refs[0].revision}} 版</small>
            <blockquote v-if="m.source_refs[0].anchor">第 {{m.source_refs[0].anchor.line}} 行起 · {{m.source_refs[0].anchor.text}}</blockquote>
            <button v-if="m.source_refs[0].conversation" @click="emit('conversation',m.source_refs[0].conversation)">查看原对话</button>
            <button class="primary" @click="decide({action:'accept',candidate:m.candidate_id,original_conversation:true})">仅原对话使用</button>
            <button @click="decide({action:'accept',candidate:m.candidate_id})">该数字人通用</button>
          </template>
          <button v-else @click="decide({action:'accept',candidate:m.candidate_id})">确认记住</button>
        </template><small v-else>请通过学习评估流程确认规则</small><button @click="decide({action:'reject',candidate:m.candidate_id})">退回</button></div>
      </article>

      </div>
      <div class="surface flow">
      <h3>希望下次记住什么？</h3>
      <small>提交后先进入待确认列表，确认记住后才会生效。</small>
      <form @submit.prevent="decide({action:'propose',category,content})">
        <textarea aria-label="记忆内容" v-model.trim="content" maxlength="2000" placeholder="例如，讲解数据库概念时先给出实例"></textarea>
        <div class="row"><select aria-label="类别" v-model="category"><option value="preference">偏好</option><option value="fact">事实</option></select><button class="primary" :disabled="!content">加入待确认</button></div>
      </form>
      </div>
      <div class="surface">
      <div class="row"><h3>已记住 · {{memories.active.length}} 条</h3><span class="spacer"/>
      <input v-if="memories.active.length" class="memory-search" type="search" aria-label="搜索已记住的内容" v-model="memorySearch" placeholder="搜索内容或类别"></div>
      <small v-if="memories.active.length>=100">仅搜索当前显示的 100 条记忆。</small>
      <p v-if="!memories.active.length">确认后的事实和偏好会出现在这里。</p>
      <p v-else-if="!filteredMemories.length">没有匹配的记忆。<button @click="memorySearch=''">清除搜索</button></p>
      <article v-for="m in filteredMemories" :key="m.memory_id"><small>{{ labels[m.category]||m.category }} · {{m.scope?.conversation?'仅原对话':m.scope?.one_off?'一次性':m.scope?.project||'该数字人通用'}}</small>
      <template v-if="m.source_refs?.[0]?.source==='task.review'">
        <small>审核反馈 · 第 {{m.source_refs[0].revision}} 版</small>
        <blockquote v-if="m.source_refs[0].anchor">第 {{m.source_refs[0].anchor.line}} 行起 · {{m.source_refs[0].anchor.text}}</blockquote>
        <button v-if="m.source_refs[0].conversation" class="plain" @click="emit('conversation',m.source_refs[0].conversation)">查看原对话</button>
      </template>
      <button v-else-if="m.scope?.conversation" class="plain" @click="emit('conversation',m.scope.conversation)">查看原对话</button>{{ m.content }}<button @click="decide({action:'expire',memory:m.memory_id})">停止使用</button></article>
      </div>
    </template>
    <template v-else>
      <div class="surface flow">
      <h3>新建学习目标</h3><small>设定目标，选择练习文档进行评测，通过后由你确认掌握。</small>
      <form @submit.prevent="learn('start')">
        <label>技能名称<input required maxlength="80" v-model.trim="name" placeholder="例如，整理会议纪要"></label>
        <label>学习目标<textarea required maxlength="500" v-model.trim="goal" placeholder="例如，列出决策、负责人和截止日期"></textarea></label>
        <button class="primary" :disabled="!name || !goal">开始学习</button>
      </form>
      </div>
      <div class="surface">
      <h3>已掌握 {{ history.skills.filter(s=>s[1]==='mastered').length }} / {{ history.skills.length }} 项技能</h3>
      <article v-for="([title,state,id,target,suite]) in history.skills" :key="id">
        <strong>{{ title }} · {{ labels[state] || state }}</strong><p>{{ target }}</p>
        <button v-if="state==='learning'" @click="learn('practice',id)">开始练习</button>
        <template v-if="state==='practicing'">
          <small v-if="!docs.length">请先到知识库导入练习成果。</small>
          <button v-else-if="!inputs[id]" @click="begin(id)">评测练习成果</button>
          <form v-else @submit.prevent="learn('evaluate',id)">
            <label>选择练习成果<select required v-model="inputs[id].doc" @change="delete reports[id]">
              <option disabled value="">请选择文档</option>
              <option v-for="d in docs" :key="d.document_id" :value="d.document_id">{{ d.rel_path }} · {{ d.document_id.slice(-6) }}</option>
            </select></label>
            <label v-if="!suite">必须包含的文字，每行一项，首次评测后固定<textarea required maxlength="500" v-model.trim="inputs[id].required"></textarea></label>
            <small v-else>沿用首次绑定的评测标准。</small>
            <button>运行评测</button>
            <div v-if="reports[id]" role="status">
              <p v-if="reports[id].verdict==='pass'">检查通过。请人工核实实际内容是否符合学习目标。</p>
              <p v-else>检查未通过。{{ reports[id].failures.join('；') }}</p>
              <button type="button" class="primary" v-if="reports[id].verdict==='pass' && reports[id].doc===inputs[id].doc" @click="learn('master',id)">确认掌握</button>
            </div>
          </form>
        </template>
      </article>
      </div>
      <div class="surface">
      <h3>最近学习记录</h3><p v-if="!history.activities.length">尚未记录学习活动。</p>
      <article v-for="([goal,status,time],i) in history.activities" :key="i"><small>{{ date(time) }} · {{ labels[status] || status }}</small>{{ goal }}</article>
      </div>
    </template>
  </fieldset>
</section>
</template>
<style scoped>
fieldset{border:0;padding:0;min-width:0;margin:18px 0;display:grid;grid-template-columns:minmax(0,1fr);gap:16px}
.paths{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:14px}
.paths button{text-align:left;justify-content:start;padding:18px;border-radius:14px;font-size:16px}
.paths button[aria-pressed=true]{background:#f5fffb;border-color:var(--green);box-shadow:inset 0 0 0 1px var(--green)}
.paths small{font-size:12px;margin-top:4px;font-weight:400}
form{display:grid;gap:14px}
form.row input,.row select{flex:1 1 150px}
form.row{display:flex}
form label{min-width:0}
.growth .surface>h3+small{margin-top:8px}
.growth select{max-width:100%}
@media(max-width:760px){.paths{gap:6px}.paths button{justify-content:center;font-size:14px;padding:12px 2px}.paths small,.paths .glyph{display:none}}
article{border-bottom:1px solid var(--line);padding:14px 0;overflow-wrap:anywhere;white-space:pre-wrap}
article small{margin-bottom:6px}
article button{margin-top:10px}
</style>
