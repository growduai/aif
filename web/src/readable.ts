const labels:Record<string,string>={
 title:'标题',task:'操作说明',explanation:'原理说明',inputs:'初始设置',model:'实验类型',version:'版本',shots:'分镜',text:'讲解',speed:'速度（米/秒）',height:'高度（米）',writes:'写入页数',shared:'共享模式',goal:'目标',status:'状态',state:'状态',revision:'版本',note:'意见',message:'说明',error:'错误',reason:'原因',result:'结果',detail:'详情',action:'操作',operation:'操作',artifacts:'交付文件',name:'名称',path:'文件路径',kind:'类型',ok:'成功',pending:'等待处理',accepted:'已通过',returned:'已退回',running:'进行中',done:'已完成',completed:'已完成',failed:'失败',cancelled:'已取消',paused:'已暂停',planned:'已规划',created:'已创建',dispatched:'已派发',scheduled:'已安排',tool:'调用能力',review:'审核',deliver:'交付',draft:'起草',projectile:'抛体运动',copy:'内存复制',quadratic:'二次函数','capability.revise':'修订作品','capability.list':'查询可用能力','capability.propose':'提交方案','code.list':'查看项目','interactive.preview':'生成互动预览'
}
export function readable(key:string){
 return Object.hasOwn(labels,key)?labels[key]:key
}
export function taskName(title:string){
 const stage=title.match(/^([a-f0-9]{64}\.md) (script|storyboard|render)$/)
 if(stage)return stage[2]==='script'?'口播稿':stage[2]==='storyboard'?'视频分镜':'讲解视频'
 const suffix=title.match(/^(.+) (script|storyboard|render)$/)
 if(suffix)return suffix[1]+' · '+(suffix[2]==='script'?'口播稿':suffix[2]==='storyboard'?'视频分镜':'讲解视频')
 return title.replace(/^待确认扩展 · (.+) \/ (.+)$/,(_,provider,op)=>readable(op)+' · '+provider)
 .replace(/^修订 · (.+) · \/title$/,'修改作品标题 · $1')
}
export function structured(value:string){
 if(!/^[\s]*[\[{]/.test(value))return
 try{return JSON.parse(value)}catch{return}
}
export function proposal(goal:string){
 const match=/^能力 ([^\n]+)\n操作 ([^\n]+)\n声明权限 ([^\n]*)\n输入文本 ([\s\S]+)$/.exec(goal)
 if(!match)return
 try{
   const text=JSON.parse(match[4])
   if(typeof text!=='string')return
   const input=structured(text)??text
   const ordered=typeof input==='object' && !Array.isArray(input) && input.title
     ?Object.fromEntries([...new Set(['title','task','model','inputs','explanation','shots',...Object.keys(input)])].filter(k=>Object.hasOwn(input,k)).map(k=>[k,input[k]]))
     :input
   return {provider:match[1],operation:match[2],permissions:match[3],input:ordered}
 }catch{return}
}
