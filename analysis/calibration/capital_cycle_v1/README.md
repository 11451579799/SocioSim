# 投资、贷款口径与到期压力

`candidate_grid.csv` 只使用 1990–2009 年。`candidate_compare.csv` 和 `settled_compare.csv` 使用 seed 1、2、42，比较同一个滞后 NFCI 路径。投资是每季实际付清的固定资本订单除以该季名义 GDP。信贷是季末本金除以季度名义 GDP 的年化值。每窗对季度比率等权平均。代码逐月查账、核对订单交付与资金来源，并对账期限贷本金。

2010–2019 年，历史私人非住宅固定形成占 GDP 的 13.22%，其中知识产权产品占 4.33 个百分点，有形设备和结构合计 8.88%。候选实际支付约 4.00%，与有形参照仍差 4.89 个百分点。模型期初替换资产约为年化 GDP 的 39.45%，历史有形净存量约为 108.33%。模拟折旧约占 GDP 的 3.79%，历史约为 6.93%。模型物理折旧月率 0.8%，资本投入调查覆盖和存量规模仍有差距。市场股权估价沿用原模型的 CPI 替换成本代理。 [BEA 私人非住宅投资](https://fred.stlouisfed.org/data/PNFI) · [BEA 知识产权产品](https://fred.stlouisfed.org/data/Y001RC1Q027SBEA) · [BEA 固定资产账户](https://www.bea.gov/itable/fixed-assets)

候选企业银行贷款为 GDP 的 8.56%，其中资本期限贷约 8.49%，其他银行贷款约 0.06%。Z.1 非金融企业存款机构贷款参照为 10.80%，公司和非公司企业分别贡献 4.65 和 6.15 个百分点。模型合并行业中的商贸金融与公共服务共约 0.86 个百分点，因此给出行业覆盖差异的上界。历史数据按借款方机构部门和贷款工具分类。 [美联储 Z.1 总序列](https://fred.stlouisfed.org/data/BOGZ1FL143168005Q) · [模型与历史分解](candidate_compare.csv)

期限贷按有形资本交付付款。企业目标借款为订单款的 60%，按现金流、抵押品与银行额度核准。工资贷款到期先用工资储备之外的现金还本，续贷只修改本金到期日。未获续贷的逾期余额优先用销售后现金偿还，期间暂停新授信和分红，超过宽限的工资周转本金由银行核销。实物投入、货款、工资和应还本金沿正常结算逐笔过账。 [Kiyotaki 与 Moore，Journal of Political Economy，1997](https://doi.org/10.1086/262072) · [Bernanke、Gertler 与 Gilchrist，Handbook of Macroeconomics](https://www.nber.org/papers/w6455)

`candidate_stress.csv` 的 seed 42 在压力首月显示续贷未获批的本金约为 0.161 模型货币单位，平静路径为 0.000259。资本付款从 7.446 降到 6.028，分红从 47.995 降到 46.670，工资仅从 107.929 降到 107.822，实际投入付款从 73.122 升至 76.248。同一压力关闭抵押折扣时，资本付款为 7.091。三种子压力试验的拖欠由现金解决。单独的银行资本约束测试把 6 单位未续本金核销，银行权益与下一笔实际放款各下降 6 单位。 [逐月试验](candidate_stress.csv) · [银行资本约束测试](../../../crates/sim-core/src/working_credit.rs#L165)

```powershell
cargo run --release --locked --offline -p sim-core --example capital_calibrate -- grid reality_policy_candidate
cargo run --release --locked --offline -p sim-core --example capital_calibrate -- compare reality_policy_candidate
cargo run --release --locked --offline -p sim-core --example capital_calibrate -- stress reality_policy_candidate
```
