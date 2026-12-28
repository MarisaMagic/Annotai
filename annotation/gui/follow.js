// One bounded latest event; no task totals, timers or progress inferred from detections.
exports.step=function(state,event){
    const current=state||{phase:'following',latest:null};
    if(event.type==='manual')return {phase:'manual',latest:current.latest};
    if(event.type==='resume')return {phase:'following',latest:current.latest};
    if(event.type==='result'){
        if(current.latest&&event.target.revision<current.latest.revision)return current;
        return {...current,latest:event.target};
    }
    return current;
};
