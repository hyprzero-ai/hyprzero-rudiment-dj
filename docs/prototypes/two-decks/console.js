(() => {
  const $ = (s, root=document) => root.querySelector(s);
  const items = [], decks = [], keys = ['a','b'];
  const clock = s => Math.floor(s/60)+':'+String(Math.floor(s%60)).padStart(2,'0');
  const timecode = s => {
    const tenths=Math.floor(Math.max(0,s)*10);
    return Math.floor(tenths/600)+':'+String(Math.floor(tenths/10)%60).padStart(2,'0')+'.'+tenths%10;
  };
  const note = text => { $('#notice').textContent=text; };
  const time = d => d.pending ?? d.media.currentTime;
  const beat = d => 60/(d.track.bpm || 120);
  const pitchText = n => (n>=0?'+':'−')+Math.abs(n).toFixed(2)+'%';
  let fileTarget=null, masterDeck=null;
  const frameMeters=['#master-left','#master-right'].map(s=>$(s));
  function button(text, action, parent, cls) {
    const b=document.createElement('button'); b.textContent=text;
    if(cls) b.className=cls; b.onclick=action; parent.append(b); return b;
  }
  function state(el, on) { el.setAttribute('aria-pressed',String(on)); }
  function momentary(control, down, up) {
    let held=false;
    const press=()=>{if(held)return;held=true;state(control,true);down();};
    const release=commit=>{if(!held)return;held=false;state(control,false);up(commit);};
    control.onpointerdown=e=>{if(e.button!==0)return;control.setPointerCapture(e.pointerId);press();e.preventDefault();};
    control.onpointerup=()=>release(true);
    control.onpointercancel=()=>release(false);
    control.onlostpointercapture=()=>release(false);
    control.onkeydown=e=>{if(e.key===' ' || e.key==='Enter'){e.preventDefault();press();}};
    control.onkeyup=e=>{if(e.key===' ' || e.key==='Enter'){e.preventDefault();release(true);}};
    control.onblur=()=>release(false);
    window.addEventListener('blur',()=>release(false));
  }
  function seek(d, seconds) {
    const s=Sound.clamp(seconds,0,Math.max(0,d.track.length-.005));
    if(d.media.readyState>=1) { d.media.currentTime=s; d.pending=null; }
    else d.pending=s;
    d.dirty=true;
  }
  function setRate(d,n) {
    d.rate=Sound.clamp(n,.84,1.16); applyPlaybackRate(d);
    const percent=(d.rate-1)*100;
    d.q('.pitch-slider').value=percent;
    d.q('.header-pitch').value=pitchText(percent);
    d.q('.bpm').value=d.track.bpm?(d.track.bpm*d.rate).toFixed(2):'';
    syncAudio(d);
  }
  function applyPlaybackRate(d) {
    d.media.playbackRate=d.rate*(1+d.nudge*.04+d.phaseCorrection);
  }
  function disableSync(d) {
    d.synced=false; d.aligning=false; d.phaseCorrection=0; applyPlaybackRate(d);
    state(d.q('.sync-select'),false);
  }
  function phaseOffset(d) {
    if(!d.track?.bpm || !masterDeck?.track?.bpm) return null;
    if(d===masterDeck) return 0;
    const difference=time(d)/beat(d)-time(masterDeck)/beat(masterDeck);
    return ((difference+.5)%1+1)%1-.5;
  }
  function alignPhase(d) {
    const offset=phaseOffset(d);
    if(offset===null) return;
    let destination=time(d)-offset*beat(d);
    if(destination<0) destination+=beat(d);
    seek(d,destination);
  }
  function syncDeck(d) {
    if(!masterDeck || d===masterDeck || !d.track?.bpm || !masterDeck.track?.bpm) {
      note('Load tracks with BPM on this deck and the master deck to sync.'); return false;
    }
    const rate=masterDeck.track.bpm*masterDeck.rate/d.track.bpm;
    if(rate<.84 || rate>1.16) {note('The master tempo is outside this deck’s ±16% pitch range.');return false;}
    d.synced=true;d.aligning=true;d.phaseCorrection=0;
    state(d.q('.sync-select'),true);setRate(d,rate);alignPhase(d);note('');
    return true;
  }
  function selectMaster(d) {
    masterDeck=d;
    for(const deck of decks) {
      if(deck===d) disableSync(deck);
      state(deck.q('.master-select'),deck===d);
      deck.q('.sync-select').disabled=deck===d;
    }
    for(const deck of decks) if(deck.synced) syncDeck(deck);
  }
  function setNudge(d,direction) {
    if(direction) {d.aligning=false;d.phaseCorrection=0;}
    d.nudge=d.track?direction:0;
    applyPlaybackRate(d);
    state(d.q('.nudge-slow'),d.nudge<0);
    state(d.q('.nudge-fast'),d.nudge>0);
  }
  function refreshPhase(d) {
    const offset=phaseOffset(d), meter=d.q('.phase-meter'), marker=d.q('.phase-marker'), stripe=d.q('.phase-offset');
    meter.classList.toggle('unavailable',offset===null);
    if(offset===null) {meter.removeAttribute('aria-valuenow');meter.setAttribute('aria-valuetext','Beatgrid unavailable');stripe.style.width='0';return;}
    const position=50+offset*100;
    marker.style.left=position+'%';
    stripe.style.left=Math.min(50,position)+'%';stripe.style.width=Math.abs(offset)*100+'%';
    meter.setAttribute('aria-valuenow',offset.toFixed(3));
    meter.setAttribute('aria-valuetext',d===masterDeck?'Tempo master':Math.abs(offset)<.01?'Beats aligned':(offset<0?'Behind':'Ahead')+' by '+Math.abs(offset).toFixed(2)+' beats');
  }
  const faderGain = v => Sound.clamp(v/100,0,1);
  function faderDb(v) {
    const gain=faderGain(v);
    return gain>0?20*Math.log10(gain):-Infinity;
  }
  function syncAudio(d) {
    const strip=d.strip; if(!strip) return;
    const ctx=Sound.engine();
    const set=(param,v)=>param.setTargetAtTime(v,ctx.currentTime,.015);
    set(strip.gain.gain,faderGain(d.level));
    set(strip.trim.gain,Sound.dbGain(d.knobs.trim));
    for(const id of ['hi','mid','low']) set(strip[id].gain,d.knobs[id]);
    const v=d.knobs.filter/100;
    strip.tone.type=v>0?'highpass':'lowpass';
    set(strip.tone.frequency, v>0 ? 22*500**v : Math.min(20000,ctx.sampleRate*.49)*.006**(-v));
    strip.sends.forEach((node,i)=>set(node.gain,d.sends[i]/100));
  }
  function playing(d) {
    const on=!d.media.paused && !d.media.ended;
    if(!on && d.nudge) setNudge(d,0);
    state(d.q('.play'),on); d.q('.play').setAttribute('aria-label',on?'Pause':'Play');
    d.dirty=true;
  }
  async function play(d) {
    if(!d.track) return;
    if(!d.media.paused) { d.playEpoch++; d.media.pause(); return; }
    const epoch=d.playEpoch;
    try {
      if(d.media.ended) seek(d,d.loop?.from ?? 0);
      if(d.synced) syncDeck(d);
      const ctx=Sound.engine(); if(!d.strip) d.strip=Sound.strip(d.media);
      syncAudio(d);
      await ctx.resume(); if(epoch!==d.playEpoch) return;
      await d.media.play(); if(epoch!==d.playEpoch) {d.media.pause();return;}
      note('');
    } catch(e) { note('Playback could not start. '+e.message); }
  }
  function setCuePoint(d,seconds) {d.cues[0]=seconds;d.dirty=true;}
  function assign(d,track) {
    d.playEpoch++;d.cuePreview=false;d.cupHeld=false;d.media.pause();disableSync(d);setNudge(d,0);
    d.track=track; d.cues=[track.cues[0]??0]; d.loop=null; d.overviewImage=null;
    d.root.classList.add('loaded');d.root.classList.toggle('art-b',track.color==='b');
    d.loopButtons.forEach(b=>state(b,false));
    d.q('.title').textContent=track.title; d.q('.artist').textContent=track.artist;
    d.q('.total').textContent=clock(track.length); d.q('.track-total').value=timecode(track.length);
    d.media.src=track.url; d.pending=track.start; d.media.load();
    d.q('.bpm').placeholder='Set'; d.media.preservesPitch=d.lock;
    d.detail.setAttribute('aria-valuemax',String(Math.floor(track.length)));
    d.overview.setAttribute('aria-valuemax',String(Math.floor(track.length)));
    setRate(d,1); d.dirty=true; playing(d); library();
  }
  function library() {
    const body=$('#tracks'); body.replaceChildren(); $('#count').textContent=String(items.length).padStart(2,'0');
    for(const [index,item] of items.entries()) {
      const tr=body.insertRow(), title=tr.insertCell(), name=document.createElement('span');
      tr.draggable=true;
      tr.ondragstart=e=>{e.dataTransfer.setData('application/x-hyprzero-dj-track',String(index));e.dataTransfer.effectAllowed='copy';};
      name.className='track-line '+item.color;
      name.append(document.createElement('i'),document.createTextNode(item.title)); title.append(name);
      tr.insertCell().textContent=item.artist;
      for(const value of [item.bpm?item.bpm.toFixed(2):'—',clock(item.length)]) {
        const cell=tr.insertCell(); cell.className='number'; cell.textContent=value;
      }
      const target=tr.insertCell();
      decks.forEach(d=>{
        const b=button(d.letter.toUpperCase(),()=>assign(d,item),target,'assign '+d.letter);
        b.classList.toggle('loaded',d.track===item); b.setAttribute('aria-label','Load '+item.title+' to Deck '+d.letter.toUpperCase());
      });
    }
  }
  function openFiles(d) { fileTarget=d; $('#files').value=''; $('#files').click(); }
  async function importFiles(files,target) {
    let loaded=false;
    for(const file of files) {
      try {
        note('Reading '+file.name+'…');
        const item=await Sound.fromFile(file); items.push(item);
        if(target && !loaded) { assign(target,item); loaded=true; } else library();
        note('');
      } catch { note('Could not decode '+file.name+'. Try a WAV or MP3 recording.'); }
    }
  }
  function updateLoop(d, enable) {
    if(!d.track) return;
    if(enable && !d.track.bpm) { note('Enter the original BPM on this deck to set a beat loop.'); return; }
    if(enable) {
      const step=beat(d), len=d.loopSize*step;
      if(len>d.track.length) { note('This loop is longer than the track.'); return; }
      const from=Math.min(d.track.length-len,d.loop?.from ?? Math.floor(time(d)/step)*step);
      d.loop={from,to:from+len}; if(time(d)<from || time(d)>=d.loop.to) seek(d,from);
    } else d.loop=null;
    d.loopButtons.forEach(b=>state(b,!!d.loop && Number(b.dataset.beats)===d.loopSize));
    d.dirty=true;
  }
  function waveformInput(d,canvas,isDetail) {
    let drag=null;
    canvas.setAttribute('aria-valuemin','0');
    function move(e) {
      if(!drag) return;
      const rect=canvas.getBoundingClientRect();
      if(isDetail) seek(d,drag.time-(e.clientX-drag.x)/rect.width*drag.view.seconds);
      else seek(d,(e.clientX-rect.left)/rect.width*d.track.length);
    }
    canvas.onpointerdown=e=>{
      if(!d.track) return;
      drag={x:e.clientX,time:time(d),view:Scope.view(d,time(d))};
      canvas.setPointerCapture(e.pointerId); if(!isDetail) move(e);
    };
    canvas.onpointermove=move;
    canvas.onpointerup=e=>{
      if(!drag) return;
      if(isDetail && Math.abs(e.clientX-drag.x)<3) {
        const rect=canvas.getBoundingClientRect(); seek(d,drag.view.left+(e.clientX-rect.left)/rect.width*drag.view.seconds);
      } else move(e);
      drag=null;
    };
    canvas.onlostpointercapture=()=>{ drag=null; };
    canvas.onkeydown=e=>{
      if(!d.track || !['ArrowRight','ArrowLeft','Home','End'].includes(e.key)) return;
      e.preventDefault();
      const dest=e.key==='Home'?0:e.key==='End'?d.track.length:time(d)+(e.key==='ArrowRight'?1:-1)*beat(d);
      seek(d,dest);
    };
  }
  function makeDeck(letter) {
    const root=$('#deck-'+letter); root.append($('#deck-template').content.cloneNode(true));
    const q=s=>$(s,root);
    const d={root,q,letter,detail:q('.detail'),overview:q('.overview'),media:new Audio(),pending:null,
      loopSize:4,zoom:8,rate:1,nudge:0,synced:false,aligning:false,phaseCorrection:0,level:100,sends:[0,0],lock:true,dirty:true,loopButtons:[],playEpoch:0,cuePreview:false,cupHeld:false,
      knobs:{trim:0,hi:0,mid:0,low:0,filter:0}};
    d.media.preload='auto'; q('[data-letter]').textContent=letter.toUpperCase();
    q('.play').onclick=()=>play(d);
    momentary(q('.cue'),()=>{
      if(!d.track) return;
      const cue=d.cues[0]??0;
      if(!d.media.paused) {d.playEpoch++;d.media.pause();seek(d,cue);}
      else if(Math.abs(time(d)-cue)>.05) setCuePoint(d,time(d));
      else {d.cuePreview=true;play(d);}
    },()=>{
      if(!d.cuePreview) return;
      d.cuePreview=false;d.playEpoch++;d.media.pause();seek(d,d.cues[0]??0);
    });
    momentary(q('.cup'),()=>{
      if(!d.track) return;
      d.cupHeld=true;d.playEpoch++;
      const cue=d.cues[0]??0;
      if(!d.media.paused) {d.media.pause();seek(d,cue);}
      else if(Math.abs(time(d)-cue)>.05) setCuePoint(d,time(d));
    },commit=>{
      if(!d.cupHeld) return;
      d.cupHeld=false;if(commit) play(d);
    });
    q('.sync-select').onclick=()=>{if(d.synced) disableSync(d);else syncDeck(d);};
    q('.master-select').onclick=()=>selectMaster(d);
    for(const [selector,direction] of [['.nudge-slow',-1],['.nudge-fast',1]]) {
      const control=q(selector);
      control.onpointerdown=e=>{if(e.button!==0)return;control.setPointerCapture(e.pointerId);setNudge(d,direction);e.preventDefault();};
      control.onpointerup=()=>setNudge(d,0);
      control.onpointercancel=()=>setNudge(d,0);
      control.onlostpointercapture=()=>setNudge(d,0);
      control.onkeydown=e=>{if(e.key===' ' || e.key==='Enter'){e.preventDefault();setNudge(d,direction);}};
      control.onkeyup=e=>{if(e.key===' ' || e.key==='Enter'){e.preventDefault();setNudge(d,0);}};
      control.onblur=()=>setNudge(d,0);
    }
    window.addEventListener('blur',()=>setNudge(d,0));
    q('.bpm').onchange=e=>{
      if(!d.track) return;
      const v=Number(e.target.value);
      if(v<35 || v>300) { setRate(d,d.rate); return; }
      disableSync(d);
      if(!d.track.bpm) {
        d.track.bpm=v;
        decks.filter(k=>k.track===d.track).forEach(k=>{setRate(k,k.rate);k.dirty=true;});
        library(); note('');
      } else setRate(d,v/d.track.bpm);
    };
    q('.bpm').onkeydown=e=>{if(e.key==='Enter') e.target.blur();};
    q('.pitch-slider').oninput=e=>{ if(d.track) {disableSync(d);setRate(d,1+Number(e.target.value)/100);} };
    for(const [selector,step] of [['.pitch-down',-1],['.pitch-up',1]]) {
      q(selector).onclick=()=>{
        if(!d.track) return;
        const hundredths=Math.round((d.rate-1)*10000)+step;
        disableSync(d);
        setRate(d,1+hundredths/10000);
      };
    }
    q('.keylock').onclick=()=>{
      d.lock=!d.lock;d.media.preservesPitch=d.lock;state(q('.keylock'),d.lock);
      q('.keylock').setAttribute('aria-label','Key Lock '+(d.lock?'on':'off'));
    };
    d.loopButtons=[1,2,4,8,16].map(value=>{
      const b=button(String(value),()=>{
        const active=!!d.loop && d.loopSize===value;
        d.loopSize=value;updateLoop(d,!active);
      },q('.segments'));
      b.dataset.beats=String(value);b.title=value+' beat loop';
      b.setAttribute('aria-label',value+' beat loop');state(b,false);return b;
    });
    function zoom() {
      q('.zoom-label').value=d.zoom+(d.track && !d.track.bpm?' divisions':' beats');
      q('[data-zoom=in]').disabled=d.zoom<=2; q('[data-zoom=out]').disabled=d.zoom>=32;
      d.dirty=true;
    }
    q('[data-zoom=in]').onclick=()=>{d.zoom=Math.max(2,d.zoom/2);zoom();};
    q('[data-zoom=out]').onclick=()=>{d.zoom=Math.min(32,d.zoom*2);zoom();}; zoom();
    waveformInput(d,d.detail,true); waveformInput(d,d.overview,false);
    d.media.onloadedmetadata=()=>{if(d.pending!==null) seek(d,d.pending);};
    d.media.onplay=()=>playing(d); d.media.onpause=()=>playing(d);
    d.media.onended=()=>{if(d.loop) {seek(d,d.loop.from);play(d);} else playing(d);};
    d.media.onseeked=()=>{d.dirty=true;};
    root.ondragover=e=>{e.preventDefault();e.dataTransfer.dropEffect='copy';root.classList.add('drag-over');};
    root.ondragleave=e=>{if(!root.contains(e.relatedTarget)) root.classList.remove('drag-over');};
    root.ondrop=e=>{
      e.preventDefault();root.classList.remove('drag-over');
      const index=e.dataTransfer.getData('application/x-hyprzero-dj-track');
      if(index!=='') { const track=items[Number(index)]; if(track) assign(d,track); }
      else importFiles(e.dataTransfer.files,d);
    };
    return d;
  }
  function makeMixer() {
    const strips=$('#mixer-strips');
    function knob(d,host,id,label,min,max,step,initial) {
      const control=document.createElement('div');control.className='knob-control';host.append(control);
      const caption=document.createElement('span');caption.textContent=label;control.append(caption);
      const wrap=document.createElement('label');wrap.className='knob '+d.letter;control.append(wrap);
      const cap=document.createElement('i');cap.setAttribute('aria-hidden','true');wrap.append(cap);
      const input=document.createElement('input');input.type='range';input.min=min;input.max=max;input.step=step;input.value=initial;wrap.append(input);
      const name='Deck '+d.letter.toUpperCase()+' '+label;input.setAttribute('aria-label',name);
      const change=()=>{
        const v=Number(input.value),angle=-135+270*(v-min)/(max-min);
        wrap.style.setProperty('--angle',angle+'deg');
        wrap.style.setProperty('--arc-start',(min===0?-135:Math.min(-2,angle))+'deg');
        wrap.style.setProperty('--arc-size',(min===0?Math.max(4,angle+135):Math.max(4,Math.abs(angle)))+'deg');
        const value=id==='filter'||id.startsWith('send')?v+'%':v.toFixed(1)+' dB';
        wrap.title=name+' · '+value;input.setAttribute('aria-valuetext',value);
        if(id.startsWith('send')) d.sends[Number(id.slice(-1))-1]=v;
        else d.knobs[id]=v;
        syncAudio(d);
      };
      let origin=null;
      input.onpointerdown=e=>{e.preventDefault();input.focus();input.setPointerCapture(e.pointerId);origin={x:e.clientX,y:e.clientY,v:Number(input.value)};};
      input.onpointermove=e=>{if(origin){input.value=origin.v+((origin.y-e.clientY)+(e.clientX-origin.x)*.25)*(max-min)/110;change();}};
      input.onlostpointercapture=()=>{origin=null;};input.oninput=change;input.ondblclick=()=>{input.value=initial;change();};change();
    }
    for(const d of decks.filter(d=>!d.fader)) {
      const strip=document.createElement('div');strip.className='mix-strip '+d.letter;strip.id='strip-'+d.letter;strip.setAttribute('aria-label','Channel '+d.letter.toUpperCase());strips.append(strip);
      const head=document.createElement('div');head.className='strip-head';strip.append(head);
      const letter=document.createElement('b');letter.className='letter '+d.letter;letter.textContent=d.letter.toUpperCase();head.append(letter);
      const grid=document.createElement('div');grid.className='knob-grid';strip.append(grid);
      for(const [id,label,limit] of [['trim','Gain',12],['filter','Filter',100],['hi','High',18],['mid','Mid',18],['low','Low',18]]) {
        knob(d,grid,id,label,-limit,limit,id==='filter'?1:.25,0);
      }
      const sends=document.createElement('div');sends.className='send-grid';strip.append(sends);
      knob(d,sends,'send1','Send 1',0,100,1,0);
      knob(d,sends,'send2','Send 2',0,100,1,0);
      const host=document.createElement('div');host.className='fader-control';strip.append(host);
      const caption=document.createElement('span');caption.textContent='Level';host.append(caption);
      const f=document.createElement('label'),input=document.createElement('input');
      f.className='fader';input.type='range';input.min=0;input.max=100;input.step=.25;input.value=d.level;input.setAttribute('aria-label','Deck '+d.letter.toUpperCase()+' channel level');f.append(input);
      host.append(f);d.fader=f;
      input.oninput=()=>{d.level=Number(input.value);f.style.setProperty('--level',d.level+'%');const db=faderDb(d.level);
        const text=Number.isFinite(db)?db.toFixed(1)+' dB':'−∞ dB';input.setAttribute('aria-valuetext',text);f.title='Deck '+d.letter.toUpperCase()+' level · '+text;syncAudio(d);};
      input.oninput();
    }
  }
  keys.forEach(k=>decks.push(makeDeck(k))); makeMixer(); selectMaster(decks[0]);
  for(const d of decks) $('#graph-deck-'+d.letter+' .node-play').onclick=()=>play(d);
  $('#master').oninput=e=>{const v=Number(e.target.value)/100;Sound.setMaster(v);$('#master-value').value=v?(20*Math.log10(v)).toFixed(1)+' dB':'−∞ dB';};
  for(const index of [1,2]) {
    const select=$('#effect-'+index);
    select.onchange=()=>Sound.setEffect(index-1,select.value);
    select.onchange();
  }
  $('#import').onclick=()=>openFiles(null); $('#files').onchange=e=>importFiles(Array.from(e.target.files),fileTarget);
  const resize=new ResizeObserver(()=>decks.forEach(d=>{d.dirty=true;}));decks.forEach(d=>resize.observe(d.detail));
  function addNodePreview(d) {
    const letter=d.letter.toUpperCase();
    const card=$('#graph-deck-a').cloneNode(true);
    card.id='graph-deck-'+d.letter;card.classList.replace('a',d.letter);
    card.setAttribute('aria-label','Deck '+letter+' node preview');
    card.querySelector('.graph-node-head>span:first-child').lastChild.textContent='DJ Deck '+letter;
    card.querySelector('.node-meter').setAttribute('aria-label','Deck '+letter+' input level');
    card.querySelector('.node-track').textContent='Empty deck';
    card.querySelector('.node-tempo').textContent='— BPM';
    card.querySelector('.node-time').textContent='0:00 / 0:00';
    const playButton=card.querySelector('.node-play');
    playButton.disabled=true;playButton.setAttribute('aria-label','Play Deck '+letter);state(playButton,false);
    playButton.onclick=()=>play(d);
    card.querySelector('.node-meter').style.setProperty('--signal','0%');
    card.querySelector('.node-meter').setAttribute('aria-valuenow','0');
    $('.node-preview-grid').append(card);
    const channel=$('#graph-mixer .node-channel.a').cloneNode(true);
    channel.classList.replace('a',d.letter);channel.querySelector('span').textContent=letter;
    channel.querySelector('.node-meter').setAttribute('aria-label','Mixer channel '+letter+' level');
    $('#graph-mixer .graph-mixer-body').insertBefore(channel,$('#graph-mixer .master-channel'));
  }
  function setDeckMode(count) {
    if(count===4 && decks.length===2) {
      for(const letter of ['c','d']) {
        const d=makeDeck(letter);decks.push(d);addNodePreview(d);resize.observe(d.detail);
        d.q('.title').textContent='Empty deck';
        d.q('.artist').textContent='Drop a track or load from the library';
      }
      makeMixer();selectMaster(masterDeck);library();
    }
    const expanded=count===4;
    $('.console').classList.toggle('four-decks',expanded);
    $('.mixer').classList.toggle('four-decks',expanded);
    $('.collection').classList.toggle('four-decks',expanded);
    $('.workspace').textContent=expanded?'Four decks':'Two decks';
    $('.mixer').setAttribute('aria-label',(expanded?'Four':'Two')+'-channel mixer');
    for(const button of document.querySelectorAll('.deck-mode button')) state(button,Number(button.dataset.decks)===count);
    for(const letter of ['c','d']) {
      const deck=decks.find(d=>d.letter===letter);
      if(deck) { deck.root.hidden=!expanded; deck.dirty=true; }
      const channel=$('#graph-mixer .node-channel.'+letter);
      if(channel) channel.hidden=!expanded;
    }
    $('#node-route').textContent=expanded?'Proposed: Decks A–D → Mixer → FX → Master':decks.length>2?'Proposed: A/B → Mixer → FX · C/D nodes retained':'Proposed: Decks A/B → Mixer → FX → Master';
  }
  for(const button of document.querySelectorAll('.deck-mode button')) button.onclick=()=>setDeckMode(Number(button.dataset.decks));
  function nodeMeter(element,db) {
    const level=Math.round(Sound.clamp((db+54)/54,0,1)*100);
    element.style.setProperty('--signal',level+'%');
    element.setAttribute('aria-valuenow',String(level));
  }
  function updateNodePreviews() {
    for(const d of decks) {
      const node=$('#graph-deck-'+d.letter),playing=!!d.track && !d.media.paused && !d.media.ended;
      node.querySelector('.node-track').textContent=d.track?.title || 'Empty deck';
      const playButton=node.querySelector('.node-play');
      playButton.disabled=!d.track;playButton.textContent=playing?'Ⅱ':'▶';state(playButton,playing);
      playButton.setAttribute('aria-label',(playing?'Pause':'Play')+' Deck '+d.letter.toUpperCase());
      node.querySelector('.node-tempo').textContent=d.track?.bpm?(d.track.bpm*d.rate).toFixed(2)+' BPM':'— BPM';
      node.querySelector('.node-time').textContent=d.track?clock(time(d))+' / '+clock(d.track.length):'0:00 / 0:00';
      const level=Scope.level(d.strip?.meter);
      nodeMeter(node.querySelector('.node-meter'),level);
      nodeMeter($('#graph-mixer .node-channel.'+d.letter+' .node-meter'),level);
    }
    nodeMeter($('#graph-mixer .master-channel .node-meter'),Math.max(Scope.level(Sound.output?.[0]),Scope.level(Sound.output?.[1])));
    for(const index of [1,2]) {
      const effect=$('#effect-'+index).value, label=$('#graph-fx [data-effect="'+index+'"]');
      label.textContent=effect;label.classList.toggle('off',effect==='Off');
    }
  }
  let lastFrame=0, lastMeter=0;
  function render(now) {
    if(now-lastFrame>=30) {
      for(const d of decks) {
        if(d.synced) {
          const target=masterDeck.track.bpm*masterDeck.rate/d.track.bpm;
          if(target<.84 || target>1.16) {disableSync(d);note('The master tempo moved outside this deck’s ±16% pitch range.');}
          else if(Math.abs(target-d.rate)>.00001) setRate(d,target);
        }
        if(d.aligning && !d.media.paused && !masterDeck.media.paused && !d.media.seeking) {
          const offset=phaseOffset(d);
          if(Math.abs(offset)<.008) {d.aligning=false;d.phaseCorrection=0;}
          else d.phaseCorrection=Sound.clamp(-offset*2,-.12,.12);
          applyPlaybackRate(d);
        }
        refreshPhase(d);
        if(!d.track || (!d.dirty && d.media.paused)) continue;
        let pos=time(d);
        if(!d.media.paused && d.loop && pos>=d.loop.to) {seek(d,d.loop.from);pos=d.loop.from;}
        Scope.detail(d,pos); Scope.overview(d,pos);
        d.q('.current-time').value=timecode(pos);
        d.q('.clock').value='−'+timecode(d.track.length-pos);
        d.q('.zoom-label').value=d.track.bpm?d.zoom+' beats':(d.zoom*.5)+' sec';
        for(const c of [d.overview,d.detail]) { c.setAttribute('aria-valuenow',Math.floor(pos));c.setAttribute('aria-valuetext',clock(pos)); }
        d.dirty=false;
      }
      lastFrame=now;
    }
    if(now-lastMeter>=60) {
      decks.forEach(d=>d.fader.style.setProperty('--signal',Math.round(Sound.clamp((Scope.level(d.strip?.meter)+54)/54,0,1)*100)+'%'));
      frameMeters.forEach((c,i)=>Scope.meter(c,Sound.output?.[i],false));updateNodePreviews();lastMeter=now;
    }
    requestAnimationFrame(render);
  }
  requestAnimationFrame(render);
  function seed(i) {
    const track=Sound.compose(i); items.push(track);assign(decks[i],track);
    if(i===0) setTimeout(()=>seed(1),0);
  }
  setTimeout(()=>seed(0),0);
})();
