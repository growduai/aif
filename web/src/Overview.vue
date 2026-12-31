<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { ChevronRight, Check, UserRound, AudioLines, Image, Badge, Film, Blocks, ClipboardCheck, BookOpen, Clapperboard, SquareCode } from 'lucide-vue-next'
import { api, type Detail, type Person, type PersonCapability, type Studio } from './api'

const props = defineProps<{ person: Person; detail: Detail; reload: () => Promise<void> }>()
const emit = defineEmits<{ go: [tab: string, key?:string]; busy: [value: boolean] }>()
type Task={task_id:string;title:string;state:string}
const reviews=ref<Task[]>([]), reviewError=ref(false)
const icons:Record<string,typeof UserRound>={persona:UserRound,voice:AudioLines,image:Image,brand:Badge,video:Film,caps:Blocks}
const studio = ref<Studio>(), caps = ref<PersonCapability[]>(), error = ref('')
const id = props.person.person_id
const step = (k: string) => studio.value?.steps[k]
const persona = computed(() => props.detail.base ? 'done' : 'none')
const voice = computed(() => step('voice')?.valid ? 'done' : step('voice')?.candidate ? 'draft' : 'none')
const images = computed(() => {
  const parts = ['portrait'].map(step)
  if (parts.every(p => p?.valid)) return 'done'
  return parts.some(p => p?.candidate) ? 'draft' : 'none'
})
const video = computed(() => {
  const parts = ['intro', 'outro'].map(step)
  if (parts.every(p => p?.valid)) return 'done'
  return parts.some(p => p?.candidate) ? 'draft' : 'none'
})
// 能力按任务需要加载，不参与基础构成进度。
const externalCaps = computed(() => (caps.value || []).filter(c => c.loaded && c.external).length)
const builtinCaps = computed(() => (caps.value || []).filter(c => c.loaded && !c.external && !c.core).length)
const cards = computed(() => [
  { key: 'persona', title: '人格', sub: '身份、性格、说话方式、行为边界。用第一人称写，发布后生效。', state: persona.value, tab: '人格', hint: props.detail.base ? `已发布 · ${props.detail.base.slice(-8)}` : '尚未发布' },
  { key: 'voice', title: '声音', sub: '试听样音，核对合成模型、音色、语速和音高。', state: voice.value, tab: '素材', hint: step('voice')?.valid ? '已确认' : step('voice')?.candidate ? '有候选待确认' : '未开始' },
  { key:'image',title:'图像',sub:'上传真人照片或生成形象，预览并选回历史版本。',state:images.value,tab:'素材',hint:step('portrait')?.valid?'主图已确认':'待确认'},
  { key:'brand',title:'品牌',sub:'独立维护品牌名称与标识。',state:step('brand')?.valid&&step('logo')?.valid?'done':step('brand')?.candidate||step('logo')?.candidate?'draft':'none',tab:'素材',hint:`${['brand','logo'].filter(k=>step(k)?.valid).length} / 2 已确认`},
  { key: 'video', title: '视频', sub: '上传真人出镜视频，管理片头和片尾。', state: video.value, tab: '素材', hint: `${['intro', 'outro'].filter(k => step(k)?.valid).length} / 2 已确认` },
  { key: 'caps', title: '能力', sub: '按具体任务加载内置或外部能力；执行前还需满足安装、授权和启用条件。', state: 'ready', tab: '能力', hint: externalCaps.value ? `已加载 ${externalCaps.value} 项外部能力，${builtinCaps.value} 项可选内置能力` : `尚未加载外部能力 · ${builtinCaps.value} 项可选内置能力已加载` },
])
const foundationalCards = computed(() => cards.value.filter(c => c.key !== 'caps'))
const doneCount = computed(() => foundationalCards.value.filter(c => c.state === 'done').length)

const next=computed(()=>foundationalCards.value.find(c=>c.state!=='done'))
const labels = { done: '已完成', draft: '进行中', none: '未开始' } as Record<string, string>
onMounted(async () => {
  api<Task[]>('people/'+id+'/tasks').then(rows=>{reviews.value=rows.filter(t=>t.state==='ReviewRequired')}).catch(()=>{reviewError.value=true})
  try {
    const path = `people/${id}`
    const [s, c] = await Promise.all([api<Studio>(`${path}/studio`), api<PersonCapability[]>(`${path}/capabilities`)])
    studio.value = s; caps.value = c
  } catch (e) { error.value = e instanceof Error ? e.message : '读取失败' }
})
</script>

<template>
  <section class="overview">
    <p role="alert" v-if="error">{{ error }}</p>
    <div class="guidance row" v-if="!error">
      <template v-if="reviews.length">
        <div><strong>有 {{reviews.length}} 项工作等你审核</strong><p>最新 · {{reviews[0].title}}</p></div>
        <button class="primary" @click="emit('go','制作',reviews[0].task_id)">审核最新成果 <ChevronRight/></button>
      </template>
      <template v-else-if="next">
        <div><strong>下一步 · 完善{{next.title}}</strong><p>{{next.sub}}</p></div>
        <button class="primary" @click="emit('go',next.tab,next.key)">完善{{next.title}} <ChevronRight/></button>
      </template>
      <template v-else>
        <div><strong>基础信息已完善</strong><p>可以安排工作，也可以先在知识库中添加参考资料。</p></div>
        <button class="primary" @click="emit('go','工作')">安排工作 <ChevronRight/></button>
      </template>
    </div>
    <div class="dashboard">
      <section class="surface profile">
        <div class="row"><h2>人物构成</h2><span class="spacer"/><strong>{{doneCount}} / 5</strong></div>
        <progress :value="doneCount" max="5" aria-label="基础完善进度"/>
        <button v-for="c in cards" :key="c.key" class="item" @click="emit('go',c.tab,c.key)">
          <span class="tile" :class="c.key"><component :is="icons[c.key]"/></span>
          <span class="copy"><strong>{{c.title}}</strong><small>{{c.hint}}</small></span>
          <span class="state" :class="c.state"><Check v-if="c.state==='done'"/>{{labels[c.state]}}</span>
          <ChevronRight/>
        </button>
      </section>
      <div class="stack">
        <section v-if="reviews.length>1 || reviewError" class="surface inbox">
          <div class="row"><ClipboardCheck/><h2>其他待审核</h2><span class="spacer"/>
            <button class="plain" @click="emit('go','制作')">全部任务 <ChevronRight/></button></div>
          <p v-if="reviewError">待审核任务读取失败。</p>
          <p v-else-if="!reviews.length">暂无待审核任务</p>
          <button class="item" v-for="t in reviews.slice(1,4)" :key="t.task_id" @click="emit('go','制作',t.task_id)">
            <span class="copy"><strong>{{t.title}}</strong><small>任务 #{{t.task_id.slice(-8)}}</small></span>
            <span class="link">查看</span><ChevronRight/>
          </button>
        </section>
        <section class="surface shortcuts">
          <h2>常用操作</h2>
          <button @click="emit('go','成长')"><BookOpen/>学习和记忆<ChevronRight/></button>
          <button @click="emit('go','制作')"><Clapperboard/>图文和视频制作<ChevronRight/></button>
          <button @click="emit('go','编程')"><SquareCode/>编程工作区<ChevronRight/></button>
        </section>
      </div>
    </div>
  </section>
</template>
<style scoped>
.guidance{justify-content:space-between;padding:18px 22px;border-radius:16px;background:#e1f2ea;margin-bottom:18px}
.guidance strong{font-size:18px}.guidance p{margin-top:3px;font-size:14px;color:#446359}
@media(max-width:520px){.guidance{align-items:stretch;flex-direction:column;padding:15px}.guidance button{width:100%}}

.dashboard{display:grid;grid-template-columns:minmax(0,1.45fr) minmax(0,1fr);gap:22px;align-items:start}
.surface{padding:22px 26px}
.stack{display:grid;gap:20px;min-width:0}
h2{font-size:18px}
.profile .row strong,.link,.inbox .row>svg{color:var(--green)}
progress{margin:15px 0 8px}
.item,.shortcuts button{width:100%;text-align:left;background:transparent;border:0;border-radius:0;padding:14px 0;gap:14px;justify-content:flex-start}
.item+.item,.shortcuts button+button{border-top:1px solid var(--line)}
.item:hover,.shortcuts button:hover{background:#f6faf9;color:var(--green)}
.copy{flex:1;min-width:0}
.copy strong{font-size:15px}
small{font-weight:400;margin-top:3px;font-size:13px}
.tile{display:grid;place-items:center;width:42px;height:42px;border-radius:13px;background:#def3eb;color:#17755e;flex:none}
.tile svg{width:21px;height:21px}
.voice{background:#efeafa;color:#7751b6}.image{background:#e6efff;color:#396cbc}.brand{background:#fff0d9;color:#a96813}.video{background:#fce8e4;color:#b35042}.caps{background:#eaf0f2;color:#516472}
.state,.inbox b{display:flex;align-items:center;gap:3px;font-size:12px;padding:3px 9px;background:#f1f4f6;color:#526471;border-radius:20px}
.state svg{width:14px;stroke-width:2.6}.done{background:#e5f6ee;color:#127356}.draft,.inbox b{background:#fff0d8;color:#995607}
.item>svg,.shortcuts button svg:last-child{color:#829692}
.shortcuts button svg:last-child{margin-left:auto}.shortcuts button svg:first-child{color:var(--green)}
.shortcuts h2{margin-bottom:10px}
.shortcuts button:last-child,.item:last-child{padding-bottom:4px}
.inbox .row{margin-bottom:3px}.inbox p{padding:20px 0 6px;font-size:14px}
@media(max-width:780px){.dashboard{grid-template-columns:1fr;gap:14px}.surface{padding:18px}.stack{gap:14px}.item{gap:9px}}
</style>
