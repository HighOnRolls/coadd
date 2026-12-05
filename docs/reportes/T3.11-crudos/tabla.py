import json, statistics as st
mb=json.load(open('resumen-mb.json')); nd=json.load(open('resumen-nodo.json'))
def m(ks,campo): return st.mean(mb[k][campo] for k in ks)
si=[k for k in mb if k.endswith('si')]; no=[k for k in mb if k.endswith('no')]
G=1024.0
print('## memoria_bloques 18-47 (3 vueltas alternadas, archivo frio); media de 3; MB salvo indicacion')
print('| metrica | con prefetch (si) | sin prefetch (no) | prediccion Opus | modelo nulo (= con prefetch) | error prediccion | error nulo |')
print('|---|---|---|---|---|---|---|')
cb=m(no,'comp_base'); cmx_no=m(no,'comp_max'); cmx_si=m(si,'comp_max')
pred=cb+1.5*G
print(f"| comprometido max | {cmx_si:.0f} | {cmx_no:.0f} | <= {pred:.0f} (base {cb:.0f} + 1536) | {cmx_si:.0f} | {'0 (cumple)' if cmx_no<=pred else f'{cmx_no-pred:.0f} sobre el tope'} | {cmx_no-cmx_si:+.0f} |")
print(f"| comprometido max - base | {cmx_si-m(si,'comp_base'):.0f} | {cmx_no-cb:.0f} | <= 1536 | {cmx_si-m(si,'comp_base'):.0f} | - | {(cmx_no-cb)-(cmx_si-m(si,'comp_base')):+.0f} |")
print(f"| disponible min | {m(si,'disp_min'):.0f} | {m(no,'disp_min'):.0f} | (sin dato) | {m(si,'disp_min'):.0f} | - | {m(no,'disp_min')-m(si,'disp_min'):+.0f} |")
print(f"| crecimiento del limite de comprometido (archivo de paginacion) | {m(si,'lim_max')-m(si,'lim_ini'):.0f} | {m(no,'lim_max')-m(no,'lim_ini'):.0f} | 0 | {m(si,'lim_max')-m(si,'lim_ini'):.0f} | {m(no,'lim_max')-m(no,'lim_ini'):.0f} | {(m(no,'lim_max')-m(no,'lim_ini'))-(m(si,'lim_max')-m(si,'lim_ini')):+.0f} |")
print(f"| uso de paginacion max (%) | {m(si,'pf_max'):.1f} | {m(no,'pf_max'):.1f} | sin crecer | {m(si,'pf_max'):.1f} | - | - |")
print(f"| C: libre min (GB) | {m(si,'cl_min'):.2f} | {m(no,'cl_min'):.2f} | sin bajar | {m(si,'cl_min'):.2f} | - | {m(no,'cl_min')-m(si,'cl_min'):+.2f} |")
print(f"| tiempo de carga (s) | {m(si,'carga_ms')/1000:.2f} | {m(no,'carga_ms')/1000:.2f} | 1-3 (sin prefetch) | {m(si,'carga_ms')/1000:.2f} | {'fuera: ' + format(m(no,'carga_ms')/1000-1,'.2f') + ' s bajo el rango' if m(no,'carga_ms')/1000<1 else '0'} | {(m(no,'carga_ms')-m(si,'carga_ms'))/1000:+.2f} |")
print('\n## Nodo real (plan 2 nodos, 18-47 en MELINA, 5 pedidos de 256 tokens)')
print('| ronda | config | prefetch resuelto | tok/s pedido 1 | mediana 2-5 | calentamiento (s) | WS max (MB) | comprometido max (MB) | disp. min (MB) | limite comprometido max (MB) | C: libre min (GB) |')
print('|---|---|---|---|---|---|---|---|---|---|---|')
cfg={'1sin':'sin tope, auto','2con':'tope 6 GB, auto','3sinsi':'sin tope, --prefetch si (control)','4sin':'sin tope, auto','5con':'tope 6 GB, auto'}
for e,d in nd.items():
    print(f"| {e} | {cfg[e]} | {d['prefetch']} | {d['tps_1']} | {d['tps_mediana_2a5']:.2f} | {d['calentamiento_s']} | {d['ws_max']:.0f} | {d['comp_max']:.0f} | {d['disp_min']:.0f} | {d['lim_max']:.0f} | {d['cl_min']:.2f} |")
sin=[nd[k]['tps_mediana_2a5'] for k in ('1sin','4sin')]; con=[nd[k]['tps_mediana_2a5'] for k in ('2con','5con')]
print(f"\nmediana 2-5: sin tope {sin} ; con tope {con}")
for nom,ref in (('4sin (tibia, sin pedido fallido)',nd['4sin']['tps_mediana_2a5']),('media de sin tope (1sin y 4sin)',st.mean(sin))):
    print(f"caida con tope vs {nom}: {(1-st.mean(con)/ref)*100:.1f} %  (prediccion Opus: 15-50 %; nulo 'sin cambios' = 0 %)")
print(f"WS max con tope: {max(nd['2con']['ws_max'],nd['5con']['ws_max']):.0f} MB (prediccion <= 6451 MB = 6,3 GB)")
