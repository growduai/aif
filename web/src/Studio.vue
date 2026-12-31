<script setup lang="ts">
import PersonDetails from './PersonDetails.vue'
import { computed, nextTick, onMounted, ref } from 'vue'
import { ArrowUp, Sprout, BookUser, Box, Clapperboard, Download, GitBranch, History, Images, MessageCircle, Plus, Upload, Blocks, Layers } from 'lucide-vue-next'
import { api, date, explain, portrait, request, stream, type Detail, type Home, type Message, type Person } from './api'
import Versions from './Versions.vue'
import Work from './Work.vue'
import Code from './Code.vue'
import { Briefcase, SquareCode } from 'lucide-vue-next'
import Growth from './Growth.vue'
import Workshop from './Workshop.vue'
import PersonCapabilities from './PersonCapabilities.vue'
import Overview from './Overview.vue'
import { render } from './render'

const props = defineProps<{ home: Home; person: Person; reload: () => Promise<void> }>()
const emit = defineEmits<{ busy: [value: boolean]; models: [] }>()
const id = props.person.person_id, path = `people/${id}`
const sections = [
  {title:'基础完善',icon:Layers,items:[['构成',Layers],['人格',BookUser],['素材',Images],['能力',Blocks],['版本',GitBranch]]},
  {title:'学习和记忆',icon:Sprout,items:[['成长',Sprout]]},
  {title:'工作和产出',icon:Briefcase,items:[['工作',Briefcase],['对话',MessageCircle],['编程',SquareCode],['制作',Clapperboard]]}
] as const
const lastPage = new Map<string,string>()
const current = computed(()=>sections.find(g=>g.items.some(([name])=>name===tab.value))||sections[0])
const learningPanel=ref<'documents'|'memories'|'growth'>('documents')
function navigate(name:string){
  lastPage.set(current.value.title,tab.value)
  tab.value=name
  clear()
  if(name==='对话')scroll()
}
function switchSection(section:typeof sections[number]){
  if(current.value!==section)navigate(lastPage.get(section.title)||section.items[0][0])
}
const initialRole=ref('')
function openCard(name:string,key?:string){initialRole.value=key||'';navigate(name)}
const tab = ref('构成'), detail = ref<Detail>(), busy = ref(false), error = ref(''), notice = ref('')
const sessions = computed(() => props.home.sessions.filter(s => s.person_id === id))
const cid = ref(''), model = ref('mock'), draft = ref(''), persona = ref(''), note = ref('')
const messages = ref<Message[]>([]), log = ref<HTMLElement>(), upload = ref<HTMLInputElement>()
const editingBase = ref<string | null>(null)
const modelKnown = computed(() => model.value === 'mock' || props.home.models.some(m => m.id === model.value))
const kinds: Record<string,string> = { voice: '声音', image: '图片', video: '视频' }
const image = computed(()=>props.person.avatar || portrait(props.person.display_name))
const profession=ref(''),audience=ref(''),mission=ref('')
function addRole(){
  const block=['# 职业与工作目标','我是一名'+profession.value+'。','我的服务对象是'+audience.value+'。','我的工作目标是'+mission.value+'。'].join('\n')
  const updated=persona.value.trim()+'\n\n'+block
  if(updated.length>32000){error.value='人格内容过长，请先精简。';return}
  persona.value=updated.trim(); profession.value='';audience.value='';mission.value=''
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
    editingBase.value = current.base
  }
  selected.value=''
  profile.value={gender:current.person.gender??'',birth_month:current.person.birth_month??'',age:current.person.birth_month?'':String(current.person.age??''),name:current.person.display_name,bio:current.person.bio,state:current.person.lifecycle_state}
  detail.value = current
}
function scroll() { nextTick(() => { if (log.value) log.value.scrollTop = log.value.scrollHeight }) }
async function switchChat(next = '') {
  if (next !== cid.value && draft.value && !confirm('切换对话将清空未发送的消息，继续吗？')) return
  const session = sessions.value.find(s => s.conversation_id === next)
  const rows = next ? await api<Message[]>(`${path}/messages/${next}`) : []
  cid.value = next; model.value = session?.model_profile || detail.value?.model || 'mock'
  draft.value = ''; messages.value = rows; scroll()
}
onMounted(() => run(async () => { await refresh(true); await switchChat(sessions.value[0]?.conversation_id) }))
function send() {
  const message = draft.value.trim()
  if (!message || !modelKnown.value) return
  run(async () => {
    const before = messages.value
    messages.value = [...before, {role:'user',content:message}, {role:'assistant',content:''}]
    draft.value = ''; scroll()
    try {
      await stream(`${path}/chat`, { conversation:cid.value || null, model:model.value, message }, (conversation, reply) => {
        cid.value = conversation
        messages.value[messages.value.length - 1].content = reply
        scroll()
      })
    } catch(e) {
      messages.value = before
      draft.value = message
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
function fillTemplate() { if (!persona.value.trim() || confirm('用模板替换当前内容？')) persona.value = template }
function publish() {
  run(async () => {
    await api(`${path}/persona`, { content:persona.value, base:editingBase.value })
    await refresh(true); notice.value = '已发布。下一轮对话使用新的人格。'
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
    <div class="identity row"><img :src="image" alt=""><div><h1>{{ person.display_name }}</h1>
      <small>{{ [person.bio || '数字人',person.gender,person.age!=null?person.age+' 岁':''].filter(Boolean).join(' · ') }} · {{ id.slice(-5) }}</small></div></div>
    <nav class="sections" aria-label="数字人工作台">
      <button v-for="item in sections" :key="item.title" :disabled="busy"
        :aria-current="item===current" @click="switchSection(item)">
        <component :is="item.icon"/>{{item.title}}
      </button>
    </nav>
    <nav v-if="current.items.length>1" class="subpages" :aria-label="current.title">
      <button v-for="[label,icon] in current.items" :key="label" :disabled="busy"
        :aria-current="label===tab" @click="navigate(label)"><component :is="icon"/>{{label}}</button>
    </nav>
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
      <div v-show="tab==='对话'" class="chat">
        <aside>
          <button :disabled="busy" @click="run(()=>switchChat())"><Plus/> 新对话</button>
          <small><History/> 最近对话</small>
          <p v-if="!sessions.length">还没有对话记录</p>
          <button v-for="s in sessions" :key="s.conversation_id" :disabled="busy" :aria-current="cid===s.conversation_id" @click="run(()=>switchChat(s.conversation_id))">
            {{ s.title || date(s.updated_at) }}<small>{{ s.model_profile==='mock'?'离线回声':s.model_profile }} · {{ s.conversation_id.slice(-5) }}</small>
          </button>
        </aside>
        <div class="thread">
          <div class="row mobile-history"><select aria-label="最近对话" :value="cid" :disabled="busy" @change="e=>run(()=>switchChat((e.target as HTMLSelectElement).value))">
            <option value="">新对话</option><option v-for="s in sessions" :key="s.conversation_id" :value="s.conversation_id">{{ date(s.updated_at) }} · {{ s.conversation_id.slice(-5) }}</option>
          </select></div>
          <div class="log" ref="log" role="log">
            <div v-if="!messages.length" class="welcome"><img :src="image" alt=""><h2>和{{ person.display_name }}聊聊</h2>
              <p>{{ detail.base ? '已启用发布的人格。' : '可以直接开始，也可以先在「人格」中设定角色和语气。' }}</p>
            </div>
            <div v-for="(msg,index) in messages" :key="index" class="message" :class="msg.role">
              <img v-if="msg.role==='assistant'" :src="image" :alt="person.display_name">
              <div v-if="msg.role==='assistant'" class="markdown" v-html="render(msg.content) || (busy ? '正在回复…' : '（空消息）')"></div>
              <div v-else>{{ msg.content }}</div>
            </div>
          </div>
          <div class="composer">
            <textarea v-model="draft" :disabled="busy" maxlength="16000" rows="3" aria-label="消息" placeholder="输入消息，Shift + Enter 换行" @keydown="onKey"></textarea>
            <div class="row"><Box/>
              <select aria-label="模型" v-model="model" :disabled="!!cid || busy">
                <option value="mock">离线回声</option><option v-for="m in home.models" :key="m.id" :value="m.id">{{ m.id }} · {{ m.model }}</option>
                <option v-if="!modelKnown" :value="model">{{ model }}（未配置）</option>
              </select>
              <button v-if="!home.models.length" class="plain" :disabled="busy" @click="emit('models')">添加模型</button>
              <span class="spacer"></span><button class="primary send" aria-label="发送" :disabled="!draft.trim() || busy || !modelKnown" @click="send"><ArrowUp/></button>
            </div>
          </div>
          <small class="hint">{{ model==='mock' ? '离线回声仅重复输入，不生成智能回复。' : '对话与上下文将发送至所选模型服务。' }}{{ cid ? ' 切换模型请新建对话。' : '' }}</small>
        </div>
      </div>
      <div v-if="tab==='人格'" class="pane">
        <h2>人格设定</h2><p>用第一人称写「我是谁、对谁说话、怎么说、什么不做」。用第三人称介绍人物时，模型会把它当成资料而不是自己的身份。发布后的下一轮对话生效；换了身份建议新建对话，旧回答会留在上下文里。</p>
        <p v-if="!detail.snapshot_matches" role="status">当前人格与分支快照不同。<button class="plain" @click="navigate('版本')">前往保存版本</button></p>
        <details><summary>补充职业与工作目标</summary>
          <form @submit.prevent="addRole">
            <label>职业<input v-model.trim="profession" required placeholder="技术自媒体人"></label>
            <label>服务对象<input v-model.trim="audience" required placeholder="数据库开发者"></label>
            <label>长期目标<input v-model.trim="mission" required placeholder="通过可复现实验讲解源码"></label>
            <button :disabled="busy||!profession||!audience||!mission">写入人格草稿</button>
            <small>请检查下方草稿，发布人格后才会进入对话。</small>
          </form>
        </details>
        <textarea v-model="persona" aria-label="人格设定" rows="14" maxlength="32000" placeholder="例如：我是一位耐心的编辑，面向第一次写长文的作者。我先问清读者和目标，再给具体的修改建议。&#10;&#10;# Identity&#10;…&#10;&#10;# Tone&#10;…&#10;&#10;# Stance&#10;…"></textarea>
        <div class="row"><small>{{ detail.base ? '当前版本 · ' + detail.base.slice(-8) : '尚未发布' }}</small>
          <button v-if="!detail.persona" class="plain" :disabled="busy" @click="fillTemplate">填入模板</button><span class="spacer"></span>
          <button class="primary" :disabled="busy || !persona.trim() || persona.trim()===detail.persona" @click="publish">发布人格</button></div>
        <details v-if="detail.history.some(r=>r.status==='archived')">
          <summary>历史人格与恢复</summary>
          <button v-for="r in detail.history.filter(r=>r.status==='archived')" :key="r.revision_id" class="plain" :disabled="busy" @click="compareRevision(r.revision_id)">比较 {{ r.published_at ? date(r.published_at) : '' }} · {{ r.revision_id.slice(-8) }}</button>
          <template v-if="selected">
            <p>与 {{ selected.slice(-8) }} 比较，减号表示当前内容，加号表示恢复后的内容。</p>
            <pre style="white-space:pre-wrap;overflow-wrap:anywhere">{{ difference || '两版内容一致' }}</pre>
            <button :disabled="busy || !difference || persona!==detail.persona || detail.person.lifecycle_state!=='active'" @click="restoreRevision">恢复为新修订</button>
          </template>
        </details>
      </div>
      <div v-if="tab==='素材'" class="pane">
        <Workshop identity :initial="initialRole" @role="initialRole=$event" :person="person" :detail="detail" :reload="reload" @busy="busy = $event" />
        <h2>作品与其他素材</h2><p>登记图片、音频和视频（单个最大 32 MiB）。素材独立保存，不会自动绑定为形象或声音。</p>
        <input hidden ref="upload" type="file" accept=".png,.jpg,.jpeg,.webp,.gif,.wav,.mp3,.flac,.m4a,.ogg,.mp4,.mov,.webm,.mkv" @change="addAsset">
        <button :disabled="busy" @click="upload?.click()"><Upload/> 添加素材</button>
        <div class="list"><div v-for="a in detail.assets" :key="a.id" class="row"><small>{{ kinds[a.kind] || a.kind }}</small>{{ a.name || a.id }}<span class="spacer"></span><small>{{ date(a.date) }}</small></div></div>
      </div>
      <Work v-if="tab==='工作'" :key="id" :person="id" :models="home.models" :reload="reload" @capabilities="navigate('能力')" @busy="busy=$event"/>
      <Code v-if="tab==='编程'" :key="id" :person="id" :models="home.models" :reload="reload" @busy="busy=$event"/>
      <Growth v-if="tab==='成长'" v-model:panel="learningPanel" :key="id" :person="id" @busy="busy=$event" />
      <Workshop v-if="tab==='制作'" :person="person" :detail="detail" :reload="reload" @busy="busy = $event" />
      <Overview v-if="tab==='构成'" :person="person" :detail="detail" :reload="reload" @go="openCard" @busy="busy=$event" />
      <PersonCapabilities v-if="tab==='能力'" :person="id" :reload="reload" @busy="busy=$event" />
      <div v-if="tab==='版本'" class="pane">
        <div class="row"><h2>版本记录</h2><small><GitBranch/>{{ detail.person.current_branch }}</small></div>
        <p>保存当前工作区内的人物快照。导出只包含最新已保存版本，不包含对话记录、未发布的页面编辑和独立登记的素材。</p>
        <form class="row" @submit.prevent="commit"><input aria-label="版本说明" v-model="note" required maxlength="160" placeholder="记录这次改变…"><button class="primary" :disabled="busy || !note.trim()">保存版本</button></form>
        <div class="list"><div v-for="c in detail.commits" :key="c.commit_id" class="row"><small>{{ c.commit_id.slice(7,15) }}</small>{{ c.message }}<span class="spacer"></span><small>{{ date(c.committed_at) }}</small></div></div>
        <Versions :detail="detail" :dirty="persona!==(detail.persona ?? '')" @busy="busy=$event" @changed="refresh().then(props.reload).catch(e=>error=explain(e))" />
        <button :disabled="busy || !detail.commits.length" @click="download"><Download/> 导出最新 .aip</button>
      </div>
    </template>
  </section>
</template>

<style scoped>
.sections{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:6px;background:#e8f0ec;padding:5px;border:0;border-radius:14px;margin:20px 0 14px}
.sections button{justify-content:center;font-size:16px;font-weight:600;border:0;border-radius:10px;padding:14px 4px}
.sections button[aria-current=true]{color:white;background:var(--green)}
.subpages{margin:0 0 14px;gap:clamp(8px,3vw,32px)}
@media(max-width:600px){.sections button{font-size:13px;gap:0}.sections svg,.subpages svg{display:none}.subpages{gap:4px}.subpages button{font-size:14px}}
</style>
