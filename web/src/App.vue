<script setup lang="ts">
import PersonDetails from './PersonDetails.vue'
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import { History, ArrowUpRight, Box, ChevronLeft, CirclePlus, FolderOpen, MessageCircle, Plus, Puzzle, Search, SlidersHorizontal, Upload, X } from 'lucide-vue-next'
import { api, request, date, explain, portrait, type Home, type Person } from './api'
import Studio from './Studio.vue'
import Capabilities from './Capabilities.vue'
import mark from '../art/mark.svg'
import one from '../art/1.svg'
import two from '../art/2.svg'
import three from '../art/3.svg'

const home = ref<Home>()
const selected = ref(''), page = ref('')
const active = computed(() => home.value?.people.find(p => p.person_id === selected.value))
const filter = ref('')
const people = computed(() => home.value?.people.filter(p =>
  [p.display_name, p.bio, p.person_id].join(' ').toLowerCase().includes(filter.value.trim().toLowerCase())))
const busy = ref(false), error = ref(''), modal = ref<HTMLDialogElement>(), mode = ref<keyof typeof titles | ''>('')
const fields = ref({gender:'',birth_month:'',age:''})
const name = ref(''), bio = ref(''), persona = ref(''), file = ref<File>()
const provider = ref('ollama'), endpoint = ref(''), model = ref(''), key = ref('')
const titles = { create: '新建数字人', import: '导入数字人', models: '对话模型' }
const examples = [
  ['林知', '写作搭档，帮我梳理文章结构、润色表达。'],
  ['云川', '研究助手，帮我整理资料、提炼关键问题。'],
  ['小满', '创意伙伴，和我一起探索故事与灵感。'],
]
function defaults() { endpoint.value = provider.value === 'ollama' ? 'http://127.0.0.1:11434' : ''; key.value = '' }
function open(kind: keyof typeof titles, preset?: string[]) {
  fields.value={gender:'',birth_month:'',age:''}
  name.value = preset?.[0] || ''; bio.value = preset?.[1] || ''; persona.value = ''; file.value = undefined
  provider.value = 'ollama'; defaults(); model.value = ''; error.value = ''
  mode.value = kind; modal.value?.showModal()
}
const avatars=new Map<string,string>()
onBeforeUnmount(()=>avatars.forEach(url=>URL.revokeObjectURL(url)))
async function load() {
  const data=await api<Home>('home')
  await Promise.all(data.people.map(async person=>{
    const key=person.completion?.avatar
    if(!key)return
    const path=`people/${person.person_id}/studio/logo/preview?candidate=${key}`
    try{
      if(!avatars.has(path))avatars.set(path,URL.createObjectURL(await (await request(path)).blob()))
      person.avatar=avatars.get(path)
    }catch{ /* A missing or disabled logo uses the local default. */ }
  }))
  home.value=data
}
onMounted(() => load().catch(e => error.value = explain(e)))
const recent=computed(()=> {
  const seen=new Set<string>()
  return (home.value?.sessions||[]).filter(s=>{
    if(seen.has(s.person_id))return false
    seen.add(s.person_id)
    return true
  }).slice(0,6)
})
const startChat=ref('')
const studio=ref<InstanceType<typeof Studio>>()
function canLeave(){
  return !studio.value?.hasDraft || confirm('离开工作台将丢失未发布的人格草稿。确定离开吗？')
}
function enter(id: string, conversation='') { if(!canLeave())return; startChat.value=conversation; selected.value = id; page.value = ''; error.value = ''; filter.value = '' }
async function submit() {
  if (busy.value) return
  busy.value = true; error.value = ''
  try {
    let person: Person | undefined
    if (mode.value === 'models') {
      await api('models', { id: name.value, provider: provider.value, model: model.value, endpoint: endpoint.value, key: key.value })
    } else {
      person = mode.value === 'import' ? await api<Person>('import', file.value!) : await api<Person>('people', { name: name.value, bio: bio.value, ...fields.value })
    // 第一步就是人格：创建时写了就直接发布，之后在「人格」页继续打磨。
    if (mode.value === 'create' && persona.value.trim()) await api(`people/${person.person_id}/persona`, { content: persona.value.trim(), base: null })
    }
    modal.value?.close()
    await load()
    if (person) enter(person.person_id)
  } catch(e) { error.value = explain(e) } finally { busy.value = false }
}
function sessions(id: string) { return home.value!.sessions.filter(c => c.person_id === id) }
</script>

<template>
  <header><div class="wrap bar">
    <button class="brand" :disabled="busy" @click="enter('')"><img :src="mark" alt="">AIF</button>
    <span class="divider"></span>
    <button v-if="active && page!=='capabilities'" class="plain" :disabled="busy" @click="enter('')"><ChevronLeft/> 我的数字人</button>
    <button v-if="page==='capabilities'" class="plain" :disabled="busy" @click="page=''"><ChevronLeft/> 返回</button>
    <span v-else-if="!active" class="caption">数字人工作台</span>
    <span class="spacer"></span>
    <span class="workspace" v-if="home"><i></i> 本机 · {{ home.workspace }}</span>
    <button class="plain" :disabled="busy || !home" @click="canLeave() && (page='capabilities', error='')"><Puzzle/> 能力管理</button>
    <button class="plain" :disabled="busy || !home" @click="open('models')"><SlidersHorizontal/> 模型设置</button>
  </div></header>
  <main class="wrap">
    <p role="alert" v-if="error && !mode">{{ error }}</p>
    <p v-if="!home && !error">正在打开工作区…</p>
    <Capabilities v-if="page==='capabilities' && home" @back="page=''" />
    <Studio ref="studio" v-else-if="active && home" :key="selected" :start-chat="startChat" :home="home" :person="active" :reload="load" @busy="busy=$event" @models="open('models')" />
    <section v-else-if="home" class="library">
      <div class="row heading">
        <div><h1>我的数字人</h1><p v-if="home.people.length">共 {{ home.people.length }} 位 · {{ home.sessions.length }} 个对话</p></div><span class="spacer"></span>
        <button @click="open('import')"><Upload/> 导入</button>
        <button class="primary" @click="open('create')"><Plus/> 新建数字人</button>
      </div>
      <template v-if="!home.people.length">
        <div class="intro">
          <div class="deck" aria-hidden="true"><img :src="two"><img :src="three"><img :src="one"></div>
          <div><p class="eyebrow">AIF &nbsp; / &nbsp; 本机工作区</p><h2>从一个名字开始</h2>
            <p>先创建数字人，聊一聊。人格、素材与版本，随时都能完善。</p>
            <button class="primary" @click="open('create')">创建第一个数字人 <ArrowUpRight/></button>
          </div>
        </div>
        <h3>也可以从示例开始</h3>
        <div class="grid"><button v-for="item in examples" :key="item[0]" class="sample" @click="open('create', item)">
          <CirclePlus/><span><strong>{{ item[0] }}</strong><small>{{ item[1] }}</small></span>
        </button></div>
      </template>
      <template v-else>
        <div class="library-layout">
          <section>
            <div class="row tools">
              <h2>人物列表</h2><span class="spacer"></span>
              <label class="search"><Search/><input type="search" placeholder="搜索名字或简介" aria-label="搜索数字人" v-model="filter"></label>
            </div>
            <div class="people-grid">
              <button class="card person-card" v-for="p in people" :key="p.person_id" @click="enter(p.person_id)">
                <span class="scenery"><span class="life"><i class="dot" :class="{full:p.lifecycle_state==='active'}"></i>{{p.lifecycle_state==='active'?'使用中':p.lifecycle_state==='paused'?'已停用':'已归档'}}</span></span>
                <div class="card-body">
                  <img :src="p.avatar || portrait(p.display_name)" alt="">
                  <h2>{{ p.display_name }} <ArrowUpRight/></h2>
                  <p>{{ p.bio || '还没有填写简介' }}</p>
                  <div v-if="p.completion" class="completeness">
                    <span>{{p.completion.next?'下一步 · 完善'+p.completion.next:'基础信息已完善'}} <b>{{p.completion.done}} / {{p.completion.total}}</b></span>
                    <progress :value="p.completion.done" :max="p.completion.total"></progress>
                  </div>
                  <small><MessageCircle/> {{ sessions(p.person_id).length }} 个对话 <span class="spacer"></span>#{{ p.person_id.slice(-5) }}</small>
                </div>
              </button>
            </div>
            <p v-if="!people?.length" class="empty">没有匹配的数字人。<button @click="filter=''">清空搜索</button></p>
          </section>
          <section class="recent surface">
            <h2><History/> 最近对话</h2>
            <button v-for="s in recent" :key="s.conversation_id" @click="enter(s.person_id,s.conversation_id)">
              <MessageCircle/><span><strong>{{home.people.find(p=>p.person_id===s.person_id)?.display_name}} · 继续对话</strong>
              <small>{{s.title && s.title!=='未命名对话'?s.title+' · ':''}}{{date(s.updated_at)}}</small></span>
            </button>
            <p v-if="!home.sessions.length">选择一位数字人开始对话，最近的记录会出现在这里。</p>
          </section>
        </div>
      </template>
    </section>
  </main>
  <dialog ref="modal" @close="mode=''; key=''" @cancel="busy && $event.preventDefault()" aria-labelledby="title">
    <form v-if="mode" @submit.prevent="submit">
      <div class="row"><h2 id="title">{{ titles[mode] }}</h2><span class="spacer"></span>
        <button type="button" class="plain" :disabled="busy" aria-label="关闭" @click="modal?.close()"><X/></button>
      </div>
      <template v-if="mode==='create'">
        <label>名字<input autofocus required maxlength="40" v-model.trim="name" placeholder="怎么称呼这位数字人？"></label>
        <PersonDetails v-model:gender="fields.gender" v-model:month="fields.birth_month" v-model:age="fields.age"/>
        <label>人格 · 第一步<textarea v-model="persona" maxlength="32000" rows="6" placeholder="用第一人称写：我是谁、对谁说话、怎么说、什么不做。例如：我是一位耐心的编辑，面向第一次写长文的作者，先问清读者和目标，再给具体建议。"></textarea></label>
        <label>简介 · 选填<textarea v-model="bio" maxlength="160" rows="2" placeholder="只用于列表里辨认，不进入对话。"></textarea></label>
        <small>数字人 = 人格 + 声音 + 图像 + 视频 + 能力。人格是身份，声音、图像、视频之后在「构成」页逐步添加，能力可以后期培养。</small>
        <small>简介用于区分人物。对话使用已发布的人格，不使用简介。</small>
      </template>
      <template v-else-if="mode==='import'">
        <label><FolderOpen/> 选择 .aip 人物包<input type="file" accept=".aip" required @change="file=($event.target as HTMLInputElement).files?.[0]"></label>
        <small>仅导入可信的 AIP 交换包（最大 32 MiB）。相同 ID 会创建副本，不会覆盖原人物。</small>
      </template>
      <template v-else>
        <div class="list"><div class="row"><Box/> 离线回声 <small>仅原样返回输入</small></div>
          <div class="row" v-for="m in home?.models" :key="m.id"><Box/> {{ m.id }} <small>{{ m.provider }} · {{ m.model }}</small></div>
        </div>
        <strong>添加模型</strong>
        <label>服务类型<select v-model="provider" @change="defaults"><option value="ollama">Ollama</option><option value="openai-compatible">OpenAI 兼容</option></select></label>
        <label>配置名<input required v-model.trim="name" pattern="[a-zA-Z0-9_\-]+" maxlength="128" placeholder="英文、数字、下划线或短横线"></label>
        <label>模型名称<input required v-model.trim="model" placeholder="服务中已有的模型 ID"></label>
        <label>服务地址<input required type="url" v-model.trim="endpoint" placeholder="https://example.com/v1"></label>
        <label v-if="provider!=='ollama'">API Key · 选填<input type="password" autocomplete="off" v-model="key"></label>
        <small>密钥将明文存入本机 AIP 工作区。使用远程服务时，对话和相关上下文会发送到所选服务。</small>
      </template>
      <p role="alert" v-if="error">{{ error }}</p>
      <button class="primary" :disabled="busy">{{ busy ? '处理中…' : mode==='create' ? '创建并进入' : mode==='import' ? '确认导入' : '保存新配置' }}</button>
    </form>
  </dialog>
</template>
