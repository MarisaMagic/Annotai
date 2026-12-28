const assert=require('node:assert/strict');
const strings=require('../../annotation/gui/strings');
for(const language of ['en','zh-CN','zh']){
    const catalog=require('../../annotation/gui/locales/'+language+'.json');
    const env={I18n:{T:key=>catalog[key]===undefined?key:catalog[key]}};
    for(const key of ['welcome.title','tool.draw','save.idle','project.menu','history','export.scope','project.upgrade']){
        assert(Object.prototype.hasOwnProperty.call(catalog,key),language+': '+key+' missing');
        assert.notEqual(strings.text(env,key),key);
    }
    assert.equal(strings.text(env,'save.idle'),'');
}
console.log('Localization: 3 catalogs passed');
