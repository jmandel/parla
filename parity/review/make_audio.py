import numpy as np, struct, sys
out=sys.argv[1]
rng=np.random.default_rng(7)
def wav(name,x,sr,fmt='s16'):
    x=np.atleast_2d(x); ch,n=x.shape; y=x.T.reshape(-1)
    if fmt=='s16': d=np.clip(np.round(y*32768),-32768,32767).astype('<i2').tobytes(); tag,b=1,16
    elif fmt=='s24':
        v=np.clip(np.round(y*8388608),-8388608,8388607).astype('<i4'); d=v.view('u1').reshape(-1,4)[:,:3].tobytes(); tag,b=1,24
    elif fmt=='f32': d=y.astype('<f4').tobytes(); tag,b=3,32
    elif fmt=='f64': d=y.astype('<f8').tobytes(); tag,b=3,64
    elif fmt=='u8': d=np.clip(np.round(y*128)+128,0,255).astype('u1').tobytes(); tag,b=1,8
    f=struct.pack('<HHIIHH',tag,ch,sr,sr*ch*b//8,ch*b//8,b)
    pad=b'\0'*(len(d)%2)
    open(f'{out}/{name}.wav','wb').write(b'RIFF'+struct.pack('<I',36+len(d)+len(pad))+b'WAVEfmt '+struct.pack('<I',16)+f+b'data'+struct.pack('<I',len(d))+d+pad)
def voice(sr,dur,f0=120,f1=None,jit=0.01,noise=0.01,formants=((700,80),(1220,90),(2600,120),(3500,150),(4500,200)),gaps=True):
    n=int(sr*dur); t=np.arange(n)/sr
    f1=f1 or f0*1.6
    f=f0+(f1-f0)*0.5*(1+np.sin(2*np.pi*t*0.9)); f*=1+jit*np.interp(t,np.arange(0,dur+.01,.01),rng.standard_normal(int(dur/.01)+2)[:len(np.arange(0,dur+.01,.01))])
    ph=np.cumsum(f)/sr; src=np.zeros(n)
    p=np.floor(ph); k=np.nonzero(np.diff(p))[0]
    src[k+1]=1+0.05*rng.standard_normal(len(k)); src+=noise*rng.standard_normal(n)
    y=src
    for F,B in formants:
        if F>=sr/2-50: continue
        r=np.exp(-np.pi*B/sr); a1=2*r*np.cos(2*np.pi*F/sr); a2=-r*r
        from scipy.signal import lfilter
        y=lfilter([1-a1-a2],[1,-a1,-a2],y)
    if gaps:
        env=np.ones(n)
        for a in np.arange(0.45,dur,0.8): env[(t>a)&(t<a+0.13)]=0.001
        w=int(.01*sr); env=np.convolve(env,np.ones(w)/w,'same'); y=y*env
    return 0.6*y/np.max(np.abs(y))
wav('v8k',voice(8000,2.3),8000)
wav('v11k',voice(11025,2.1,200,330),11025)
wav('v22k',voice(22050,1.777,90),22050)
wav('v48k',voice(48000,1.6,180),48000)
wav('v96k_f32',voice(96000,1.2,110),96000,'f32')
wav('v44_24',voice(44100,1.31,230),44100,'s24')
a=voice(44100,1.5,100); b=voice(44100,1.5,240)
wav('stereo_diff',np.stack([a,0.5*b]),44100)
wav('stereo_anti',np.stack([a,-a+0.001*b]),44100,'f32')
wav('clipped',np.clip(4*voice(44100,1.4,130),-1,0.99997),44100)
wav('dc',0.3*voice(16000,1.5,130)+0.4,16000)
c=np.zeros(16000); c[7000]=0.9; wav('click',c,16000)
wav('click_f64',np.where(np.arange(22050)==9999,1.0,0.0),22050,'f64')
wav('quiet',voice(44100,1.4,150)*3e-4,44100)
wav('vquiet_f32',voice(44100,1.0,150)*1e-7,44100,'f32')
wav('loud_f32',voice(44100,1.0,150)*25,44100,'f32')
wav('odd_rate',voice(7919,1.9,140),7919)
wav('odd_len',voice(44100,12347/44100+0.7,170),44100)
wav('u8',voice(11025,1.5,120),11025,'u8')
wav('noise',0.2*rng.standard_normal(30000),24000,'f32')
t=np.arange(48000)/32000; wav('sine',0.5*np.sin(2*np.pi*220*t),32000)
wav('square',0.5*np.sign(np.sin(2*np.pi*100*t+.1)),32000)
wav('step',np.concatenate([np.zeros(9000),0.4*np.ones(9000)]),16000)
wav('zero_then_voice',np.concatenate([np.zeros(16000),voice(16000,1.0,110,gaps=False),np.zeros(12000)]),16000)
wav('three_ch',np.stack([voice(16000,1.1,110),voice(16000,1.1,210),voice(16000,1.1,310)]),16000)
wav('chirp',0.5*np.sin(2*np.pi*(60*t+400*t*t)),32000)
wav('tiny',voice(16000,0.09,150,gaps=False),16000)
wav('long2min',np.concatenate([voice(16000,30,90+30*i) for i in range(4)]),16000)
