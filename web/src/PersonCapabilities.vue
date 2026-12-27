<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Blocks, Puzzle } from 'lucide-vue-next'
import { api, explain, request, type PersonCapability } from './api'

const props = defineProps<{ person: string; reload: () => Promise<void> }>()
const emit = defineEmits<{ busy: [value: boolean] }>()
const rows = ref<PersonCapability[]>(), busy = ref(false), error = ref('')
const builtin = computed(() => (rows.value || []).filter(c => !c.external))
const external = computed(() => (rows.value || []).filter(c => c.external))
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
    <p>能力按数字人加载。内置能力随 AIP 提供，外部能力先在工作区「能力管理」安装，再在这里加载给这位数字人。没加载的能力不会出现在对话、任务和制作入口里。</p>
    <p role="alert" v-if="error">{{ error }}</p>
    <p v-if="!rows && !error">正在读取…</p>
    <template v-if="rows">
      <h3><Puzzle/> 内置</h3>
      <div class="list">
        <div v-for="c in builtin" :key="c.id" class="row cap">
          <div class="text"><strong>{{ c.title }}</strong><small>{{ c.description }}</small></div><span class="spacer"></span>
          <small v-if="c.core">基本能力</small>
          <label v-else class="switch"><input type="checkbox" :checked="c.loaded" :disabled="busy" @change="toggle(c)"> {{ c.loaded ? '已加载' : '未加载' }}</label>
        </div>
      </div>
      <h3>外部安装</h3>
      <div v-if="!external.length" class="list"><p>工作区还没有安装外部能力。到顶部「能力管理」安装后回到这里加载。</p></div>
      <div class="list">
        <div v-for="c in external" :key="c.id" class="row cap">
          <div class="text"><strong>{{ c.id }} <code>{{ c.version }}</code></strong><small>{{ c.operations.join(' · ') }}</small>
            <small v-if="c.issues.length" class="issue">{{ c.issues.join('；') }}</small>
            <small v-else-if="!c.enabled" class="issue">工作区未启用，先到「能力管理」启用</small></div><span class="spacer"></span>
          <label class="switch"><input type="checkbox" :checked="c.loaded" :disabled="busy || !!c.issues.length || !c.enabled" @change="toggle(c)"> {{ c.loaded ? '已加载' : '未加载' }}</label>
        </div>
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
.text code { font-size: 12px }
.issue { color: #8a5a00 }
.switch { display: flex; align-items: center; gap: 8px; font-size: 14px; white-space: nowrap }
.switch input { width: auto; margin: 0 }
</style>
