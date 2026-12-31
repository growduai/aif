<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Blocks, Puzzle, Search, ChevronDown, LockKeyhole, AudioLines, Image, Badge, Film, MessageSquare, CodeXml, NotebookText, Brain, UserRound, BookOpen, Archive, Mic, Clapperboard } from 'lucide-vue-next'
import { api, explain, request, type PersonCapability } from './api'
import { render } from './render'

const props = defineProps<{ person: string; reload: () => Promise<void> }>()
const emit = defineEmits<{ busy: [value: boolean] }>()
const rows = ref<PersonCapability[]>(), busy = ref(false), error = ref(''), openId = ref('')
const query=ref(''), filter=ref('全部'), notice=ref('')
const filters=['全部','可使用','需要配置','未加载','外部安装']
const icons:Record<string,typeof Blocks>={voice:AudioLines,image:Image,brand:Badge,video:Film,chat:MessageSquare,code:CodeXml,persona:UserRound,document:NotebookText,memory:Brain,learning:BookOpen,bundle:Archive,narration:Mic,production:Clapperboard}
const icon=(c:PersonCapability)=>c.external?Puzzle:icons[c.id.slice(4)]||Blocks
const blocked=(c:PersonCapability)=>c.external&&(!c.enabled||c.issues.length>0)
function matchesFilter(c:PersonCapability,key:string){
  if(key==='可使用')return c.loaded&&!blocked(c)
  if(key==='需要配置')return blocked(c)
  if(key==='未加载')return !c.loaded&&!blocked(c)
  return key==='全部'||c.external
}
const visible=computed(()=>(rows.value||[]).filter(c=>{
  const matches=[c.id,c.title,c.description,...c.operations].join(' ').toLowerCase().includes(query.value.trim().toLowerCase())
  return matches && matchesFilter(c,filter.value)
}))
const count=computed(()=>rows.value?.filter(c=>c.loaded&&!blocked(c)).length||0)
function open(c: PersonCapability) { openId.value = openId.value === c.id ? '' : c.id }
async function load() { rows.value = await api<PersonCapability[]>(`people/${props.person}/capabilities`) }
onMounted(() => run(load))
async function run(fn: () => Promise<void>) {
  if (busy.value) return
  error.value = ''; notice.value=''; busy.value = true; emit('busy', true)
  try { await fn() } catch(e) { error.value = explain(e) } finally { busy.value = false; emit('busy', false) }
}
function toggle(c: PersonCapability) {
  run(async () => {
    rows.value = await (await request(`people/${props.person}/capabilities/${c.id}`, { enabled: !c.loaded })).json()
    notice.value=(c.title||c.id)+(c.loaded?' 已停用':' 已加载')
    await props.reload()
  })
}
</script>

<template>
  <section class="inner caps">
    <div class="inner-head">
      <div>
        <div class="inner-title"><h2>人物能力</h2><span class="pill ok" v-if="rows">可使用 {{count}} / {{rows.length}}</span></div>
        <p>开关仅影响当前数字人。需要配置的扩展请在「扩展管理」中检查。</p>
      </div>
      <label class="search"><Search/><input type="search" v-model="query" aria-label="搜索能力" placeholder="搜索名称或用途"></label>
    </div>
    <p role="alert" v-if="error">{{ error }}</p>
    <p v-if="!rows&&!error">正在读取能力…</p>
    <template v-if="rows">
      <div class="inner-controls">
        <div class="segments cap-filters"><button v-for="key in filters" :key="key" :aria-pressed="filter===key" @click="filter=key">{{key}} {{rows.filter(c=>matchesFilter(c,key)).length}}</button></div>
        <small aria-live="polite">{{notice||'共 '+visible.length+' 项'}}</small>
      </div>
      <div class="cap-grid">
        <section v-for="c in visible" :key="c.id" class="surface flow" :class="{expanded:openId===c.id}">
          <div class="inner-title">
            <span class="glyph" :class="c.external?'orange':c.core?'blue':c.id==='aip.voice'||c.id==='aip.memory'?'violet':''"><component :is="icon(c)"/></span>
            <div class="name"><h3>{{c.title||c.id}}</h3><small>{{c.external?'外部安装':'内置能力'}}</small></div>
            <span v-if="c.core" class="pill"><LockKeyhole/>基础必需</span>
            <button v-else class="toggle" role="switch" :aria-label="c.title||c.id" :aria-checked="c.loaded"
              :disabled="busy || (!c.loaded && blocked(c))" @click="toggle(c)"><i/></button>
          </div>
          <p>{{c.description || c.operations.join(' · ') || '暂无说明'}}</p>
          <small v-if="blocked(c)" class="issue">{{c.issues.join('；')||'请先在扩展管理中启用'}}</small>
          <div class="row">
            <span class="pill" :class="blocked(c)?'warn':c.loaded?'ok':''">{{blocked(c)?'需要配置':c.loaded?'可使用':'未加载'}}</span>
            <span class="spacer"/>
            <button class="plain" :aria-expanded="openId===c.id" @click="open(c)">{{openId===c.id?'收起':'查看详情'}}<ChevronDown/></button>
          </div>
          <div v-if="openId===c.id" class="footline detail">
            <small>{{c.id}} · {{c.version}}</small>
            <template v-if="c.external">
              <p>操作 {{c.operations.join('、')||'未声明'}}</p>
              <p>权限 {{c.permissions.map(p=>p+(c.granted.includes(p)?'（已授权）':'（待授权）')).join('、')||'未声明'}}</p>
            </template>
            <div v-if="c.details" class="markdown" v-html="render(c.details)"></div>
          </div>
        </section>
      </div>
      <div v-if="!visible.length" class="surface flow">
        <h3>{{filter==='外部安装'&&!query?'尚未安装外部能力':'没有匹配的能力'}}</h3>
        <button @click="filter='全部';query=''">查看全部能力</button>
      </div>
    </template>
  </section>
</template>
<style scoped>
.cap-grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:16px;margin:18px 0;align-items:stretch}
.cap-grid .surface{display:flex;flex-direction:column;gap:12px;padding:18px 20px;min-height:188px}
.cap-grid:has(.expanded){align-items:start}
.cap-grid .surface:hover{border-color:#accbbf}
.cap-grid .name{flex:1;min-width:80px}
.cap-grid .name small{font-size:12px;margin-top:2px}
.cap-grid p{overflow-wrap:anywhere}
.cap-grid .row{margin-top:auto}
.cap-grid .pill svg{width:13px;height:13px}
.cap-grid .plain{padding:4px;font-weight:450;font-size:13px}
.cap-grid .plain[aria-expanded=true] svg{transform:rotate(180deg)}
.detail{margin-top:0;overflow-wrap:anywhere}
.detail :deep(h3){margin:16px 0 6px}
.issue{color:#905e1b}
.toggle{border:0;padding:0;min-height:36px;background:none}
.toggle i{display:block;width:40px;background:#bac7c2;border-radius:16px;padding:3px}
.toggle i:before{content:'';display:block;background:white;border-radius:100%;width:16px;height:16px;box-shadow:0 1px 3px #0002}
.toggle[aria-checked=true] i{background:#15816b}
.toggle[aria-checked=true] i:before{transform:translateX(18px)}
@media(max-width:1000px){.cap-grid{grid-template-columns:repeat(2,minmax(0,1fr))}}
@media(max-width:670px){.cap-grid{grid-template-columns:minmax(0,1fr)}.search{width:100%}.cap-grid .surface{min-height:0}}
</style>
