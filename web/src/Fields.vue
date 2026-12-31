<script setup lang="ts">
import {readable} from './readable'
defineProps<{value:unknown;depth?:number;field?:string}>()
</script>
<template>
  <span v-if="value===null || value===undefined || value===''">未填写</span>
  <span v-else-if="typeof value==='boolean'">{{value?'是':'否'}}</span>
  <span class="literal" v-else-if="typeof value!=='object'">{{['state','status','operation','kind','model'].includes(field||'')?readable(String(value)):value}}</span>
  <details v-else-if="(depth||0)>=5"><summary>查看详细数据</summary><pre>{{JSON.stringify(value,null,2)}}</pre></details>
  <span v-else-if="!Object.keys(value).length">暂无内容</span>
  <dl v-else>
    <div v-for="(item,key) in value" :key="key">
      <dt>{{Array.isArray(value)?Number(key)+1:readable(String(key))}}</dt>
      <dd><Fields :field="String(key)" :depth="(depth||0)+1" :value="item"/></dd>
    </div>
  </dl>
</template>
<style scoped>
dl,dd{margin:0;min-width:0}
dl{display:grid;gap:10px;line-height:1.65;overflow-wrap:anywhere}
dl>div{display:grid;grid-template-columns:minmax(60px,18%) minmax(0,1fr);gap:12px}
dt{color:#42645b;font-size:.94rem;font-weight:600}
.literal,pre{white-space:pre-wrap;overflow-wrap:anywhere}
@media(max-width:650px){dl>div{display:block}dd{padding-left:8px;border-left:2px solid #dae8e1}}
</style>
