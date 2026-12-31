<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { ArrowRight, Check, CircleDashed, Sparkles } from 'lucide-vue-next'
import { api, type Detail, type Person, type PersonCapability, type Studio } from './api'

const props = defineProps<{ person: Person; detail: Detail; reload: () => Promise<void> }>()
const emit = defineEmits<{ go: [tab: string, key?:string]; busy: [value: boolean] }>()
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
const next = computed(() => foundationalCards.value.find(c => c.state !== 'done'))
const labels = { done: '已完成', draft: '进行中', none: '未开始' } as Record<string, string>
onMounted(async () => {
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
    <div class="progress">
      <div class="bar"><i :style="{ width: (doneCount / 5 * 100) + '%' }"></i></div>
      <strong>{{ doneCount }} / 5</strong><span>{{ doneCount === 5 ? '人格与表现素材已齐备。能力按任务需要加载，之后仍可持续完善。' : `下一步：${next?.title}。` }}</span>
    </div>
    <div class="cards">
      <article v-for="c in cards" :key="c.key" :class="['card', c.state]">
        <div class="head"><Check v-if="c.state === 'done'"/><Sparkles v-else-if="c.state === 'ready'"/><CircleDashed v-else/><h3>{{ c.title }}</h3><span class="spacer"></span><small>{{ c.state === 'ready' ? '按需加载' : labels[c.state] }}</small></div>
        <p>{{ c.sub }}</p>
        <small>{{ c.hint }}</small>
        <button :class="c.state === 'done' || c.state === 'ready' ? 'plain' : 'primary'" @click="emit('go', c.tab,c.key)">{{ c.state === 'none' ? '开始' : c.state === 'ready' ? '管理能力' : '继续完善' }}<ArrowRight/></button>
      </article>
    </div>
    <p class="tip"><Sparkles/> 随时可以去「对话」，不要求先完成全部五项。只想写稿的用户有人格就够；需要出镜或配音时再补声音、图像和视频。</p>
  </section>
</template>

<style scoped>
.overview { margin-top: 8px }
.progress { display: flex; align-items: center; gap: 14px; margin: 6px 0 22px; font-size: 14px; color: #456459 }
.progress .bar { flex: 1; height: 8px; background: #e3eae3; border-radius: 999px; overflow: hidden }
.progress .bar i { display: block; height: 100%; background: var(--green); transition: none }
.progress strong { color: #163c32; font-size: 16px }
.cards { display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); gap: 14px }
@media (max-width: 1000px) { .cards { grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)) } }
.card { background: var(--paper); border: 1px solid var(--line); border-radius: 18px; padding: 16px; display: flex; flex-direction: column; gap: 10px }
.card.done { border-color: #9fc3ad }
.card.draft { border-color: #d9a441 }
.head { display: flex; align-items: center; gap: 8px }
.head h3 { margin: 0; font-size: 17px }
.head svg { width: 20px; height: 20px; color: var(--green) }
.card.draft .head svg { color: #b9852a }
.head small { color: #456459; font-weight: 400 }
.card p { margin: 0; font-size: 13px; line-height: 1.55; color: #456459; flex: 1 }
.card > small { font-size: 13px; color: #163c32 }
.card button { justify-content: center; gap: 6px }
.card button svg { width: 16px; height: 16px }
.tip { display: flex; gap: 8px; margin-top: 22px; font-size: 13px; color: #456459 }
.tip svg { width: 16px; height: 16px; flex: none; margin-top: 2px }
</style>
