<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Blocks, Puzzle } from 'lucide-vue-next'
import { api, explain, request, type PersonCapability } from './api'
import { render } from './render'

const props = defineProps<{ person: string; reload: () => Promise<void> }>()
const emit = defineEmits<{ busy: [value: boolean] }>()
const rows = ref<PersonCapability[]>(), busy = ref(false), error = ref(''), openId = ref('')
const builtin = computed(() => (rows.value || []).filter(c => !c.external))
const external = computed(() => (rows.value || []).filter(c => c.external))
function open(c: PersonCapability) { openId.value = openId.value === c.id ? '' : c.id }
async function load() { rows.value = await api<PersonCapability[]>(`people/${props.person}/capabilities`) }
onMounted(() => run(load))
async function run(fn: () => Promise<void>) {
  if (busy.value) return
  error.value = ''; busy.value = true; emit('busy', true)
  try { await fn() } catch(e) { error.value = explain(e) } finally { busy.value = false; emit('busy', false) }
}
function toggle(c: PersonCapability) {
  run(async () => {
    rows.value = await (await request(`people/${props.person}/capabilities/${c.id}`, { enabled: !c.loaded })).json()
    await props.reload()
  })
}
</script>

<template>
  <section class="pane caps">
    <div class="row"><h2><Blocks/> 这个数字人的能力</h2></div>
    <p>能力按数字人加载。内置能力随 AIP 提供，外部能力先在工作区「能力管理」安装，再在这里加载给这位数字人。没加载的能力不会出现在对话、任务和制作入口里。点名称可展开详细说明。</p>
    <p role="alert" v-if="error">{{ error }}</p>
    <p v-if="!rows && !error">正在读取…</p>
    <template v-if="rows">
      <h3><Puzzle/> 内置</h3>
      <div class="list">
        <template v-for="c in builtin" :key="c.id">
          <div class="row cap">
            <button class="link text" @click="open(c)"><strong>{{ c.title }}</strong><small>{{ c.description }}</small></button><span class="spacer"></span>
            <small v-if="c.core">基本能力</small>
            <label v-else class="switch"><input type="checkbox" :checked="c.loaded" :disabled="busy" @change="toggle(c)"> {{ c.loaded ? '已加载' : '未加载' }}</label>
          </div>
          <div v-if="openId === c.id" class="detail markdown" v-html="render(c.details)"></div>
        </template>
      </div>
      <h3>外部安装</h3>
      <div v-if="!external.length" class="list"><p>工作区还没有安装外部能力。到顶部「能力管理」安装后回到这里加载。</p></div>
      <div class="list">
        <template v-for="c in external" :key="c.id">
          <div class="row cap">
            <button class="link text" @click="open(c)"><strong>{{ c.title || c.id }} <code>{{ c.id }} · {{ c.version }}</code></strong><small>{{ c.description || c.operations.join(' · ') }}</small>
              <small v-if="c.issues.length" class="issue">{{ c.issues.join('；') }}</small>
              <small v-else-if="!c.enabled" class="issue">工作区未启用，先到「能力管理」启用</small></button><span class="spacer"></span>
            <label class="switch"><input type="checkbox" :checked="c.loaded" :disabled="busy || (!c.loaded && (!!c.issues.length || !c.enabled))" @change="toggle(c)"> {{ c.loaded ? '已加载' : '未加载' }}</label>
          </div>
          <div v-if="openId === c.id" class="detail">
            <p>操作 {{c.operations.join('、') || '未声明'}}</p>
            <p>权限 {{c.permissions.map(p=>p+(c.granted.includes(p)?'（已授权）':'（待授权）')).join('、') || '未声明'}}</p>
            <p>{{c.ready&&c.loaded?'当前人物可用':'请检查安装、授权、启用与加载状态'}}</p>
            <div v-if="c.details" class="markdown" v-html="render(c.details)"></div>
            <p v-else class="hint">这个能力没有提供详细说明。操作与权限说明见顶部「能力管理」。</p>
          </div>
        </template>
      </div>
    </template>
  </section>
</template>

<style scoped>
.caps h2 { display: flex; align-items: center; gap: 8px; margin: 0 }
.caps h3 { display: flex; align-items: center; gap: 6px; margin: 22px 0 6px; font-size: 15px; color: #456459 }
.cap { padding: 10px 0 }
.text { display: flex; flex-direction: column; gap: 3px; min-width: 0 }
.text small { color: #456459; font-weight: 400 }
.link { background: none; border: 0; padding: 0; text-align: left; cursor: pointer; color: inherit; font: inherit }
.link:hover strong { text-decoration: underline }
.detail { border: 1px dashed var(--line); border-radius: 12px; padding: 12px 16px; margin: 4px 0 10px; font-size: 14px }
.detail :deep(h3) { margin: 10px 0 6px; font-size: 14px; color: #1a433a }
.detail :deep(ul), .detail p { margin: 4px 0 }
.hint { color: #456459 }
.switch { display: flex; align-items: center; gap: 8px; font-size: 14px; white-space: nowrap }
.switch input { width: auto; margin: 0 }
.issue { color: #8a5a00 }
.spacer { flex: 1 }
</style>
