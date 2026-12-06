/* The demo compositions, playback and waveform all use the same samples. */
const Sound = (() => {
  const tau = 2 * Math.PI;
  const rate = 22050;
  const clamp = (x, a, b) => Math.max(a, Math.min(b, x));
  const dbGain = db => 10 ** (db / 20);
  let context, master, output, sendBuses, effectRoutes;
  let volume = .8;
  const selectedEffects = ['Delay','Reverb'];

  function reverbImpulse(ctx) {
    const length=Math.round(ctx.sampleRate*1.4);
    const impulse=ctx.createBuffer(2,length,ctx.sampleRate);
    let seed=1985;
    for(let channel=0;channel<2;channel++) {
      const data=impulse.getChannelData(channel);
      for(let i=0;i<length;i++) {
        seed=(Math.imul(seed,1664525)+1013904223)>>>0;
        data[i]=(seed/2147483648-1)*(1-i/length)**2.2;
      }
    }
    return impulse;
  }

  function engine() {
    if (!context) {
      context = new (window.AudioContext || window.webkitAudioContext)();
      master = context.createGain();
      master.gain.value = volume;
      master.channelCount = 2; master.channelCountMode = 'explicit';
      const split = context.createChannelSplitter(2);
      output = [context.createAnalyser(),context.createAnalyser()];
      master.connect(context.destination); master.connect(split);
      output.forEach((m,i) => { m.fftSize = 1024; split.connect(m,i); });
      sendBuses=[context.createGain(),context.createGain()];
      const impulse=reverbImpulse(context);
      effectRoutes=sendBuses.map((bus,i)=>{
        const delayInput=context.createGain(),reverbInput=context.createGain();
        delayInput.gain.value=selectedEffects[i]==='Delay'?1:0;
        reverbInput.gain.value=selectedEffects[i]==='Reverb'?1:0;
        const delay=context.createDelay(2),feedback=context.createGain(),delayWet=context.createGain();
        delay.delayTime.value=.375;feedback.gain.value=.31;delayWet.gain.value=.8;
        bus.connect(delayInput).connect(delay);delay.connect(delayWet).connect(master);
        delay.connect(feedback).connect(delay);
        const reverb=context.createConvolver(),reverbWet=context.createGain();
        reverb.buffer=impulse;reverbWet.gain.value=.6;
        bus.connect(reverbInput).connect(reverb).connect(reverbWet).connect(master);
        return {delayInput,reverbInput,delayWet,reverbWet};
      });
    }
    return context;
  }

  function waveFile(samples) {
    const bytes = new ArrayBuffer(44 + samples.length * 2);
    const view = new DataView(bytes);
    function label(at, value) {
      for (let i = 0; i < value.length; i++) view.setUint8(at + i, value.charCodeAt(i));
    }
    label(0, 'RIFF'); view.setUint32(4, bytes.byteLength - 8, true); label(8, 'WAVE');
    label(12, 'fmt '); view.setUint32(16, 16, true); view.setUint16(20, 1, true);
    view.setUint16(22, 1, true); view.setUint32(24, rate, true);
    view.setUint32(28, rate * 2, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true);
    label(36, 'data'); view.setUint32(40, samples.length * 2, true);
    for (let i = 0; i < samples.length; i++) view.setInt16(44 + i * 2, Math.round(clamp(samples[i], -1, 1) * 32767), true);
    return new Blob([bytes], {type: 'audio/wav'});
  }

  function compose(which) {
    const b=which===1, bpm=b?128:126, beat=60/bpm, bars=b?56:64;
    const samples=new Float32Array(Math.round(bars*4*beat*rate));
    const roots=b?[46,49,42,44]:[41,44,39,46];
    const bassSteps=b?[0,0,7,0,12,3,0,7]:[0,7,0,10,0,3,7,-2];
    let rng=b?83:187;
    const noise=()=>{rng=(Math.imul(rng,1664525)+1013904223)>>>0;return rng/2147483648-1;};
    const voices=new Map();
    // Render instruments once per note, then sequence and overlap their tails.
    function voice(kind,n=0) {
      const key=kind+' '+n; if(voices.has(key)) return voices.get(key);
      const length={kick:.39,snare:.30,hat:.11,open:.32,rim:.14,bass:.46,chord:.85,lead:.46,rise:.72}[kind];
      const v=new Float32Array(Math.ceil(length*rate)), f=440*2**((n-69)/12);
      let previous=0,shade=0;
      for(let i=0;i<v.length;i++) {
        const t=i/rate, r=noise(), hiss=(r-previous)*.6; previous=r;
        shade+=.24*(r-shade);
        const p=tau*f*t, env=(attack,decay)=>(1-Math.exp(-attack*t))*Math.exp(-decay*t);
        let s=0;
        switch(kind) {
          case 'kick': s=Math.sin(tau*(47*t+2.9*(1-Math.exp(-39*t))))*Math.exp(-14*t)+hiss*.24*Math.exp(-310*t); break;
          case 'snare': {
            const clap=Math.exp(-47*t)+(t>.012?.72*Math.exp(-55*(t-.012)):0)+(t>.028?.82*Math.exp(-33*(t-.028)):0);
            s=(hiss*.57+shade*.48)*clap+.45*Math.sin(tau*(177*t+.54*(1-Math.exp(-42*t))))*Math.exp(-32*t); break;
          }
          case 'hat': case 'open': {
            const ring=Math.sin(t*27880+1.9*Math.sin(t*16410))*.16;
            s=(hiss+ring)*env(2800,kind==='hat'?91:15); break;
          }
          case 'rim': s=(Math.sin(2670*t)+.7*Math.sin(3916*t))*.47*env(1400,54); break;
          case 'bass': {
            const body=Math.sin(p+.8*Math.exp(-14*t)*Math.sin(2*p));
            s=(body+.25*Math.sin(2*p)+.14*Math.sin(3*p))*env(156,8.5); break;
          }
          case 'chord': {
            const tone=u=>Math.sin(u)+.22*Math.sin(2*u)+.10*Math.sin(3*u);
            s=(tone(p)+tone(p*1.188)+tone(p*1.499)+.35*tone(p*2.005))*.29*env(b?100:36,b?5:6.5); break;
          }
          case 'lead': s=(Math.sin(p+1.8*Math.exp(-13*t)*Math.sin(2*p))+.3*Math.sin(2.006*p))*.75*env(340,11);break;
          case 'rise': s=(shade*.7+hiss*.4)*(t/length)**2;break;
        }
        v[i]=s*Math.min(1,(v.length-i)/(rate*.014));
      }
      voices.set(key,v);return v;
    }
    function hit(at,kind,amp,n=0) {
      if(!amp) return;
      const v=voice(kind,n), start=Math.round(at*rate);
      for(let j=0;j<v.length && start+j<samples.length;j++) samples[start+j]+=v[j]*amp;
    }
    for(let bar=0;bar<bars;bar++) {
      const root=roots[Math.floor(bar/4)%4], phrase=bar%8;
      const intro=bar<4, outro=bar>=bars-4;
      const bridge=bar>=24 && bar<32, full=bar>=8 && !bridge && !outro;
      const deep=bar>=4 && !outro && (!bridge || bar>=30);
      const kicks=b?[0,4,8,12]:phrase%3===0?[0,3,7,10,14]:[0,6,10];
      for(let step=0;step<16;step++) {
        const at=(bar*4+step/4)*beat, swung=at+(step%2?beat*(b?.024:.068):0);
        if(kicks.includes(step) && (!bridge || bar>=31)) hit(at,'kick',step===0?.79:step%4===0?.72:.53);
        if(!intro && !outro && (step===4 || step===12)) hit(at+.006,'snare',bridge?.26:step===12?.8:.65);
        if(full && [3,7,11,15].includes(step) && (bar+step)%3===0) hit(swung+.008,'snare',.19);
        if(!bridge || bar%2===1) {
          if(step%2===0 || (full && (step+bar)%3===0)) {
            const open=full && (step===6 || (b && step===14));
            hit(swung,open?'open':'hat',(open?.37:.11+((step*7+bar)%5)*.048)*(intro?.53:1));
          }
        }
        if(deep && (b?[1,3,6,9,11,14]:[0,3,5,9,12,15]).includes(step)) {
          hit(swung,'bass',(step%3===0?.60:.37)*(bridge?.57:1),root-5+bassSteps[(step+Math.floor(bar/2))%8]);
        }
        if(!intro && !outro && (b?[2,8,13]:[1,7,11]).includes(step) && (full || bridge || phrase%2===0)) {
          const f=root+(b?17:12)+(step===13?7:0);
          hit(swung,'chord',bridge?.46:b?.37:.23,f);hit(swung+beat*.75,'chord',.087,f);
        }
        if(full && (b?[0,5,7,12,15]:[2,8,13]).includes(step)) {
          const n=root+24+[0,3,7,10,5,12,7,3][(step+bar)%8];hit(swung,'lead',b?.28:.22,n);
        }
        if(step===13 || (phrase===7 && step>=10 && step%2===0)) hit(swung,'rim',step===13?.17:.27);
        if(phrase===7 && step===10 && !intro) hit(at,'rise',.33);
        if(phrase===7 && step>=14 && !outro) hit(swung,'snare',(step-13)*.23);
      }
    }
    for(let i=0;i<samples.length;i++) {
      samples[i]=Math.tanh(samples[i]*1.25)*.86*Math.min(1,i/(rate*.01),(samples.length-i)/(rate*.55));
    }
    return {
      title:b?'Glass Meridian':'Copper Lines',artist:'Ferment Sessions',bpm,
      length:samples.length/rate,url:URL.createObjectURL(waveFile(samples)),
      peaks:analyse([samples],rate),cues:[0],
      start:(b?38.5:62.5)*beat,color:b?'b':'a'
    };
  }

  // Each level stores signed peaks, sum of squares in four bands, and measured
  // frames. Combining energy and frame counts preserves RMS at every zoom.
  function analyse(channels, sr) {
    const length = channels[0].length;
    const hop = Math.max(32, Math.ceil(length / 220000));
    const count = Math.ceil(length / hop);
    const make = n => Array.from({length:7}, () => new Float64Array(n));
    const first = make(count);
    const lowCut = 1 - Math.exp(-tau * 230 / sr), highCut = 1 - Math.exp(-tau * 2600 / sr);
    for (const signal of channels) {
      let low = 0, broad = 0;
      for (let bin = 0; bin < count; bin++) {
        let min = 0, max = 0, energy = 0, lo = 0, mid = 0, hi = 0;
        const start = bin * hop, stop = Math.min(length, start + hop);
        for (let i = start; i < stop; i++) {
          const s = signal[i]; low += lowCut * (s-low); broad += highCut * (s-broad);
          const m = broad - low, h = s - broad;
          min = Math.min(min,s); max = Math.max(max,s); energy += s*s; lo += low*low; mid += m*m; hi += h*h;
        }
        first[0][bin] = Math.min(first[0][bin],min); first[1][bin] = Math.max(first[1][bin],max);
        const scale = 1 / channels.length;
        first[2][bin] += energy * scale; first[3][bin] += lo * scale;
        first[4][bin] += mid * scale; first[5][bin] += hi * scale;
        first[6][bin] = stop - start;
      }
    }
    const levels = [first];
    while (levels.at(-1)[0].length > 1) {
      const prior = levels.at(-1), n = prior[0].length, next = make(Math.ceil(n / 2));
      for (let i = 0; i < next[0].length; i++) {
        const a = i * 2, b = Math.min(n-1,a+1);
        next[0][i] = Math.min(prior[0][a],prior[0][b]); next[1][i] = Math.max(prior[1][a],prior[1][b]);
        for (let k = 2; k < 7; k++) next[k][i] = prior[k][a] + (a===b?0:prior[k][b]);
      }
      levels.push(next);
    }
    return {levels,hz:sr / hop,sampleRate:sr};
  }

  async function fromFile(file) {
    const decoded = await engine().decodeAudioData(await file.arrayBuffer());
    const channels = Array.from({length:Math.min(2,decoded.numberOfChannels)}, (_, i) => decoded.getChannelData(i));
    return {title:file.name.replace(/\.[^.]+$/,''),artist:'Local file',bpm:null,length:decoded.duration,
      peaks:analyse(channels,decoded.sampleRate),url:URL.createObjectURL(file),cues:[0],start:0,color:''};
  }
  function strip(media) {
    const ctx = engine();
    const filter = (type,frequency) => {
      const node = ctx.createBiquadFilter(); node.type = type; node.frequency.value = frequency; return node;
    };
    const hi = filter('highshelf',3500), mid = filter('peaking',900), low = filter('lowshelf',230);
    const tone = filter('lowpass',ctx.sampleRate / 2); tone.Q.value = .707;
    const trim = ctx.createGain(), gain = ctx.createGain(), meter = ctx.createAnalyser();
    const sends=[ctx.createGain(),ctx.createGain()];
    sends.forEach((node,i)=>{node.gain.value=0;gain.connect(node).connect(sendBuses[i]);});
    meter.fftSize = 512;
    ctx.createMediaElementSource(media).connect(trim).connect(low).connect(mid).connect(hi).connect(tone);
    tone.connect(meter).connect(gain).connect(master);
    return {trim,hi,mid,low,tone,gain,meter,sends};
  }
  function setMaster(v) { volume = v; if (master) master.gain.setTargetAtTime(v,context.currentTime,.012); }
  function setEffect(index,name) {
    if(!['Delay','Reverb','Off'].includes(name) || ![0,1].includes(index)) return;
    selectedEffects[index]=name;
    if(context) {
      const route=effectRoutes[index];
      route.delayInput.gain.setTargetAtTime(name==='Delay'?1:0,context.currentTime,.015);
      route.reverbInput.gain.setTargetAtTime(name==='Reverb'?1:0,context.currentTime,.015);
      route.delayWet.gain.setTargetAtTime(name==='Delay'?.8:0,context.currentTime,.015);
      route.reverbWet.gain.setTargetAtTime(name==='Reverb'?.6:0,context.currentTime,.015);
    }
  }
  return {compose,fromFile,strip,engine,setMaster,setEffect,dbGain,clamp,get output(){return output;}};
})();
