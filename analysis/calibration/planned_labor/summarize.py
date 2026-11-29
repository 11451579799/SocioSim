#!/usr/bin/env python3
"""Summarize the shared T1 strike-wedge NDJSON into a 12-row paired CSV."""
import csv, hashlib, json, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
RAW = ROOT / 'target' / 'strike_wedge_raw'
OUT = Path(__file__).resolve().parent / 'sector_decomposition.csv'
START, END = 16001, 20000
CASES = {'control': RAW / 'legacy_baseline.ndjson', 'strike_off': RAW / 'legacy_strike_off.ndjson'}
SECTORS = ['Agriculture','FossilEnergy','CleanPower','MiningMetallurgy','HeavyMachinery',
           'Chemicals','ConsumerMfg','Construction','Logistics','InfoCompute',
           'PublicServices','CommerceFinance']
FIELDS = [
    'opening_demand','opening_output','opening_inventory','market_target','quota_target',
    'stock_blended','blended','cap_ceiling','productive_capacity','upstream_multiplier',
    'embargo_multiplier','adjusted_bottleneck','shock_multiplier','import_exposure',
    'import_share','import_financing_open','planned_output','direct_labor','desired_labor',
    'goods_available','interfirm_order','export_order','order_qty','sold_qty','closing_inventory',
    'replacement_value','actual_labor','output','transaction_price','closing_price','input_fill',
    'input_expense','inventory_change_value','import_financing_close'
]
RAW_FIELDS = ['high_order_raw','low_order_raw','operating_order_raw','public_capital_order_raw',
              'high_paid_raw','low_paid_raw','government_paid_raw','government_operating_attributed_raw',
              'export_paid_raw','import_order_raw','import_paid_raw','product_tax_raw',
              'wage_bill_raw','firm_wages_paid_raw']
MACRO_FIELDS = ['nominal_gdp','real_gdp','labor_force','productive_labor_cap','desired_productive_labor',
                'actual_productive_labor','labor_scale','admin_labor','strike_labor_loss',
                'applied_strike_labor_loss','employed_labor','unemployment','capacity_utilization',
                'report_wage_share','configured_markup','high_mpc','low_mpc','thrift_drag',
                'import_supply_ratio','meso_capacity_multiplier','market_transaction_drag']

def read_case(path):
    rows=[]
    with path.open(encoding='utf-8') as f:
        for line in f:
            row=json.loads(line)
            if START <= int(row['tick']) <= END:
                rows.append(row)
    ticks=[int(r['tick']) for r in rows]
    if len(rows)!=4000 or ticks != list(range(START,END+1)):
        raise SystemExit(f'{path}: expected contiguous ticks {START}..{END}, got {len(rows)} rows')
    return rows

def avg(values): return sum(values)/len(values) if values else float('nan')
def total(sector_rows, field): return sum(float(s[field]) for s in sector_rows)
def ratio(a,b): return a/b if b else float('nan')
def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()

cases={name:read_case(path) for name,path in CASES.items()}
sector_names=SECTORS
if any(len(t['sectors'])!=12 for ticks in cases.values() for t in ticks):
    raise SystemExit('expected exactly 12 sectors on every tick')

out=[]
for i,name in enumerate(sector_names):
    rec={'sector':name,'ticks':4000}
    by_case={}
    for case, ticks in cases.items():
        sec=[t['sectors'][i] for t in ticks]
        by_case[case]=sec
        for field in FIELDS:
            rec[f'{case}_{field}_mean']=avg([float(s[field]) for s in sec])
        for field in RAW_FIELDS:
            rec[f'{case}_{field}_mean_model_units']=avg([int(s[field]) for s in sec])/1_000_000
        for label in ('productive_capacity','temporary_derating','demand','floor','tie'):
            rec[f'{case}_first_{label}_ticks']=sum(s['first_limit']==label for s in sec)
        # Pooled ratios avoid an unweighted mean of tick ratios.
        rec[f'{case}_sold_to_orders']=ratio(total(sec,'sold_qty'), total(sec,'order_qty'))
        rec[f'{case}_imports_paid_to_orders']=ratio(sum(int(s['import_paid_raw']) for s in sec),sum(int(s['import_order_raw']) for s in sec))
        rec[f'{case}_realized_output_to_plan']=ratio(total(sec,'output'),total(sec,'planned_output'))
        rec[f'{case}_price_to_accounting_unit_cost_markup_proxy']=ratio(
            sum(float(s['output'])*float(s['transaction_price']) for s in sec),
            sum(float(s['input_expense'])+int(s['wage_bill_raw'])/1_000_000 for s in sec))-1.0
        rec[f'{case}_product_tax_paid_model_units']=sum(int(s['product_tax_raw']) for s in sec)/1_000_000
    for field in FIELDS:
        rec[f'delta_{field}_mean_strike_off_minus_control']=rec[f'strike_off_{field}_mean']-rec[f'control_{field}_mean']
    for field in RAW_FIELDS:
        a=rec[f'strike_off_{field}_mean_model_units']; b=rec[f'control_{field}_mean_model_units']
        rec[f'delta_{field}_mean_model_units_strike_off_minus_control']=a-b
    for label in ('productive_capacity','temporary_derating','demand','floor','tie'):
        rec[f'delta_first_{label}_ticks']=rec[f'strike_off_first_{label}_ticks']-rec[f'control_first_{label}_ticks']
    for field in ('sold_to_orders','imports_paid_to_orders','realized_output_to_plan','price_to_accounting_unit_cost_markup_proxy'):
        rec[f'delta_{field}_strike_off_minus_control']=rec[f'strike_off_{field}']-rec[f'control_{field}']
    out.append(rec)

with OUT.open('w',newline='',encoding='utf-8') as f:
    writer=csv.DictWriter(f,fieldnames=list(out[0].keys()),lineterminator='\n')
    writer.writeheader(); writer.writerows(out)

print(f'output={OUT} bytes={OUT.stat().st_size} rows={len(out)} sha256={sha(OUT)} ticks={START}-{END}')
for name,path in CASES.items():
    print(f'{name}_sha256={sha(path)} rows={sum(1 for _ in path.open(encoding="utf-8"))}')
    macro=cases[name]
    print(f'{name}_macro_means='+json.dumps({k:avg([float(r[k]) for r in macro]) for k in MACRO_FIELDS},sort_keys=True))
