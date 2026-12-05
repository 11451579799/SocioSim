use crate::engine::pro_rata_credit_allocation;
use crate::sfc::{LedgerError, SfcLedger};
use crate::{MONEY_SCALE, Money, NUM_SECTORS, SectorId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapitalSettlementPolicy {
    pub term_months: u64,
    pub collateral_advance_rate: f64,
    pub debt_service_cash_share: f64,
    /// Physical goods in a bundle that installs one unit of productive capacity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goods_per_installed_unit: Option<f64>,
    /// Firms seek a term advance for this share of orders to preserve operating cash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_financed_share: Option<f64>,
}

impl CapitalSettlementPolicy {
    pub(crate) fn validate(self) -> Result<(), String> {
        if !(1..=120).contains(&self.term_months) {
            return Err("capital_settlement.term_months must be in [1, 120]".into());
        }
        for (field, value) in [
            ("collateral_advance_rate", self.collateral_advance_rate),
            ("debt_service_cash_share", self.debt_service_cash_share),
        ] {
            if !(0.0..=1.0).contains(&value) {
                return Err(format!("capital_settlement.{field} must be in [0, 1]"));
            }
        }
        if self.goods_per_installed_unit.is_some_and(|units| !(0.25..=8.0).contains(&units)) {
            return Err("capital_settlement.goods_per_installed_unit must be in [0.25, 8]".into());
        }
        if self.target_financed_share.is_some_and(|share| !(0.0..=1.0).contains(&share)) {
            return Err("capital_settlement.target_financed_share must be in [0, 1]".into());
        }
        Ok(())
    }
}

/// Nominal transaction flows and replacement-cost values, with installed capital in productive units.
#[derive(Debug, Clone, Copy, Default)]
pub struct CapitalSettlement {
    pub ordered: Money,
    pub deliverable: Money,
    pub paid: Money,
    /// Part of paid purchases filled from other buyers' unpaid reservations.
    pub reallocated: Money,
    pub self_funded: Money,
    pub loan_originations: Money,
    pub principal_scheduled: Money,
    pub principal_repaid: Money,
    pub principal_written_off: Money,
    pub outstanding_principal: Money,
    pub installed_capital: f64,
    pub opening_replacement_cost: f64,
    pub replacement_cost_depreciation: f64,
    pub by_asset: [CapitalAssetFlows; 2],
    pub by_borrower: [CapitalBorrowerFlows; NUM_SECTORS],
}

/// Structures use the construction supplier. Other suppliers form the model's
/// equipment bundle. The opening stock is valued with the same buyer recipe.
#[derive(Debug, Clone, Copy, Default)]
pub struct CapitalAssetFlows {
    pub opening_stock_value: f64,
    pub closing_stock_value: f64,
    pub depreciation_value: f64,
    pub replacement: CapitalOrderStages,
    pub expansion: CapitalOrderStages,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CapitalOrderStages {
    pub ordered: Money,
    pub available: Money,
    pub paid: Money,
    pub delivered_goods: f64,
    pub installed: f64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CapitalBorrowerFlows {
    pub ordered: Money,
    pub available: Money,
    pub paid: Money,
    pub delivered_goods: f64,
    pub installed: f64,
    pub credit_application: Money,
    pub collateral_headroom: Money,
    pub cash_flow_headroom: Money,
    pub offer_before_panic: Money,
    pub credit_approved: Money,
    pub credit_drawn: Money,
    pub opening_principal: Money,
    /// Principal at or past final contractual maturity, before this month's collections.
    pub matured_principal: Money,
    pub installment_due: Money,
    pub principal_recovered: Money,
    pub written_off: Money,
    pub closing_matured_principal: Money,
    pub closing_principal: Money,
}

/// This month's decision feeds next month's capital order.
#[derive(Debug, Clone, Copy, Default)]
pub struct InvestmentDecision {
    pub opening_rate: f64,
    pub replacement_rate: f64,
    pub utilization_signal: f64,
    pub operating_return_signal: f64,
    pub borrowing_cost_signal: f64,
    pub equity_valuation_signal: f64,
    pub external_finance_signal: f64,
    pub desired_rate: f64,
    pub next_order_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CapitalLoan {
    pub buyer: usize,
    pub matures_at: u64,
    pub principal: Money,
}

pub(crate) struct CapitalOrders {
    /// Physical quantities indexed by [supplier][buyer].
    quantity: [[f64; NUM_SECTORS]; NUM_SECTORS],
    pub unit_cost: [f64; NUM_SECTORS],
    goods_per_installed_unit: f64,
    replacement_share: [f64; NUM_SECTORS],
    structures_value_share: [f64; NUM_SECTORS],
    depreciation_rate: f64,
}

pub(crate) struct CapitalCredit {
    pub total_limit: Money,
    pub ordinary_limit: Option<Money>,
    pub panic_approval_share: f64,
    pub nominal_rate: f64,
    pub collateral_multiplier: f64,
    pub unpaid_debt_service: [Money; NUM_SECTORS],
}

pub(crate) struct CapitalPurchases {
    pub flows: CapitalSettlement,
    pub installed: [f64; NUM_SECTORS],
    pub sales: [Money; NUM_SECTORS],
    pub panic_withheld: Money,
}

impl CapitalOrders {
    pub(crate) fn add_closing_stock(&self, flows: &mut CapitalSettlement, capital: &[f64; NUM_SECTORS]) {
        for (buyer, units) in capital.iter().enumerate() {
            let value = units * self.unit_cost[buyer];
            let structures = value * self.structures_value_share[buyer];
            flows.by_asset[0].closing_stock_value += value - structures;
            flows.by_asset[1].closing_stock_value += structures;
        }
    }

    pub(crate) fn from_opening_stock(
        capital: [f64; NUM_SECTORS],
        investment_rates: [f64; NUM_SECTORS],
        input_weights: &[[f64; NUM_SECTORS]; NUM_SECTORS],
        prices: [f64; NUM_SECTORS],
        legacy_unit_cost: f64,
        depreciation_rate: f64,
        terms: CapitalSettlementPolicy,
    ) -> Self {
        let goods_per_installed_unit = terms.goods_per_installed_unit.unwrap_or(1.0);
        let weights = std::array::from_fn::<_, NUM_SECTORS, _>(|buyer| {
            input_weights.iter().enumerate().filter(|(seller, _)| *seller != buyer)
                .map(|(_, row)| row[buyer].max(0.0)).sum::<f64>()
        });
        let quantity = std::array::from_fn(|seller| std::array::from_fn(|buyer| {
            // A sector cannot buy its own inventory. Normalize its orders over other suppliers.
            if seller == buyer || weights[buyer] == 0.0 {
                0.0
            } else {
                capital[buyer] * investment_rates[buyer].max(0.0) * goods_per_installed_unit
                    * input_weights[seller][buyer].max(0.0) / weights[buyer]
            }
        }));
        let unit_cost = std::array::from_fn(|buyer| {
            if terms.goods_per_installed_unit.is_none() || weights[buyer] == 0.0 {
                return legacy_unit_cost;
            }
            prices.iter().enumerate().filter(|(seller, _)| *seller != buyer)
                .map(|(seller, price)| price * input_weights[seller][buyer].max(0.0))
                .sum::<f64>() * goods_per_installed_unit / weights[buyer]
        });
        let replacement_share = investment_rates.map(|rate| {
            if rate > 0.0 { (depreciation_rate / rate).min(1.0) } else { 0.0 }
        });
        let construction = SectorId::Construction as usize;
        let structures_value_share = std::array::from_fn(|buyer| {
            if buyer == construction || weights[buyer] == 0.0 {
                return 0.0;
            }
            let bundle_value: f64 = prices.iter().enumerate().filter(|(seller, _)| *seller != buyer)
                .map(|(seller, price)| price * input_weights[seller][buyer].max(0.0)).sum();
            prices[construction] * input_weights[construction][buyer].max(0.0) / bundle_value
        });
        Self { quantity, unit_cost, goods_per_installed_unit, replacement_share, structures_value_share, depreciation_rate }
    }

    pub(crate) fn demand(&self, supplier: usize) -> f64 {
        self.quantity[supplier].iter().sum()
    }

    pub(crate) fn settle(
        &self,
        ledger: &mut SfcLedger,
        inventory: &mut [f64; NUM_SECTORS],
        fill: [f64; NUM_SECTORS],
        prices: [f64; NUM_SECTORS],
        payroll_reserve: [Money; NUM_SECTORS],
        operating_cash: [Money; NUM_SECTORS],
        terms: CapitalSettlementPolicy,
        credit: CapitalCredit,
        tick: u64,
    ) -> Result<CapitalPurchases, LedgerError> {
        let mut orders = CapitalSettlement::default();
        for buyer in 0..NUM_SECTORS {
            let value = ledger.firm_capital_stock[buyer] * self.unit_cost[buyer];
            let structures = value * self.structures_value_share[buyer];
            orders.by_asset[0].opening_stock_value += value - structures;
            orders.by_asset[1].opening_stock_value += structures;
        }
        for asset in &mut orders.by_asset {
            asset.depreciation_value = asset.opening_stock_value * self.depreciation_rate;
        }
        let mut invoices = [[Money::ZERO; NUM_SECTORS]; NUM_SECTORS];
        let mut full_invoices = [[Money::ZERO; NUM_SECTORS]; NUM_SECTORS];
        let mut own = [Money::ZERO; NUM_SECTORS];
        let mut eligible = [Money::ZERO; NUM_SECTORS];
        for (buyer, invoice) in invoices.iter_mut().enumerate() {
            for (seller, price) in prices.iter().copied().enumerate() {
                let ordered = self.quantity[seller][buyer];
                // Round down at the invoice line, so payment never buys more than the reserved quantity.
                let charge = |quantity: f64| Money::checked_from_rounded_raw(
                    (quantity * price * MONEY_SCALE as f64).floor(),
                ).ok_or(LedgerError::ArithmeticOverflow);
                full_invoices[buyer][seller] = charge(ordered)?;
                orders.ordered = orders.ordered.checked_add(full_invoices[buyer][seller])
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                invoice[seller] = charge(ordered * fill[seller])?;
            }
            let due = SfcLedger::checked_sum(*invoice)?;
            let borrower = &mut orders.by_borrower[buyer];
            borrower.ordered = SfcLedger::checked_sum(full_invoices[buyer])?;
            borrower.available = due;
            orders.deliverable = orders.deliverable.checked_add(due).ok_or(LedgerError::ArithmeticOverflow)?;
            own[buyer] = ledger.firm_deposits[buyer].checked_sub(payroll_reserve[buyer])
                .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
            let desired_advance = due.checked_mul_rate(terms.target_financed_share.unwrap_or(0.0))
                .ok_or(LedgerError::ArithmeticOverflow)?.max(due - own[buyer].min(due));
            borrower.credit_application = desired_advance;
            if desired_advance == Money::ZERO { continue; }
            let debt = ledger.bank_loans[buyer];
            let secured_limit = Money::checked_from_f64(
                (ledger.firm_capital_stock[buyer] * self.unit_cost[buyer] * terms.collateral_advance_rate
                    * credit.collateral_multiplier).max(0.0),
            ).ok_or(LedgerError::ArithmeticOverflow)?;
            // Stress the first monthly installment (straight-line principal plus interest).
            let monthly_debt_service_share = 1.0 / terms.term_months as f64 + credit.nominal_rate.max(0.0) / 12.0;
            let affordable_principal = operating_cash[buyer].max_zero()
                .checked_mul_rate(terms.debt_service_cash_share / monthly_debt_service_share)
                .ok_or(LedgerError::ArithmeticOverflow)?;
            borrower.collateral_headroom = secured_limit.checked_sub(debt)
                .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
            borrower.cash_flow_headroom = affordable_principal.checked_sub(debt)
                .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
            if credit.unpaid_debt_service[buyer] == Money::ZERO {
                eligible[buyer] = desired_advance.min(borrower.collateral_headroom).min(borrower.cash_flow_headroom);
            }
        }

        if let Some(ordinary_limit) = credit.ordinary_limit {
            let ordinary: [Money; NUM_SECTORS] = std::array::from_fn(|buyer| {
                if SectorId::ALL[buyer].is_necessity() { Money::ZERO } else { eligible[buyer] }
            });
            let allocation = pro_rata_credit_allocation(ordinary, ordinary_limit)?;
            for (buyer, limit) in allocation.into_iter().enumerate() {
                if !SectorId::ALL[buyer].is_necessity() {
                    eligible[buyer] = limit;
                }
            }
        }
        let approved = pro_rata_credit_allocation(eligible, credit.total_limit)?;
        let mut installed = [0.0; NUM_SECTORS];
        let mut sales = [Money::ZERO; NUM_SECTORS];
        let mut panic_withheld = Money::ZERO;
        let mut advances = [Money::ZERO; NUM_SECTORS];
        let mut payments = [[Money::ZERO; NUM_SECTORS]; NUM_SECTORS];
        let mut released = [Money::ZERO; NUM_SECTORS];
        for (buyer, invoices) in invoices.into_iter().enumerate() {
            let advance = approved[buyer].checked_mul_rate(credit.panic_approval_share)
                .ok_or(LedgerError::ArithmeticOverflow)?.min(approved[buyer]);
            panic_withheld = approved[buyer].checked_sub(advance)
                .and_then(|withheld| panic_withheld.checked_add(withheld))
                .ok_or(LedgerError::ArithmeticOverflow)?;
            let due = SfcLedger::checked_sum(invoices)?;
            let self_funded = own[buyer].min(due - advance);
            let budget = self_funded.checked_add(advance).ok_or(LedgerError::ArithmeticOverflow)?;
            advances[buyer] = advance;
            payments[buyer] = pro_rata_credit_allocation(invoices, budget)?;
            own[buyer] -= self_funded;
            for (seller, reserved) in invoices.into_iter().enumerate() {
                released[seller] = released[seller].checked_add(reserved - payments[buyer][seller])
                    .ok_or(LedgerError::ArithmeticOverflow)?;
            }
        }

        // Reoffer unpaid capital reservations once, pro rata among the remaining
        // orders that can pay from cash above the same reserve. Credit approvals
        // and cash from capital sales cannot be recycled within this clearing.
        let mut bids = [[Money::ZERO; NUM_SECTORS]; NUM_SECTORS];
        if released.iter().any(|value| *value > Money::ZERO) {
            for buyer in 0..NUM_SECTORS {
                let unmet = std::array::from_fn(|seller| {
                    if released[seller] > Money::ZERO {
                        full_invoices[buyer][seller] - payments[buyer][seller]
                    } else {
                        Money::ZERO
                    }
                });
                bids[buyer] = pro_rata_credit_allocation(unmet, own[buyer])?;
            }
            for (seller, available) in released.into_iter().enumerate() {
                let offers: [Money; NUM_SECTORS] = std::array::from_fn(|buyer| bids[buyer][seller]);
                let accepted = pro_rata_credit_allocation(offers, available)?;
                for (buyer, payment) in accepted.into_iter().enumerate() {
                    payments[buyer][seller] += payment;
                    orders.reallocated = orders.reallocated.checked_add(payment)
                        .ok_or(LedgerError::ArithmeticOverflow)?;
                }
            }
        }

        for (buyer, payments) in payments.into_iter().enumerate() {
            let advance = advances[buyer];
            let paid = SfcLedger::checked_sum(payments)?;
            ledger.post_capital_purchase(buyer, payments, advance, tick.saturating_add(terms.term_months))?;
            orders.paid = orders.paid.checked_add(paid).ok_or(LedgerError::ArithmeticOverflow)?;
            orders.self_funded = orders.self_funded.checked_add(paid - advance).ok_or(LedgerError::ArithmeticOverflow)?;
            orders.loan_originations = orders.loan_originations.checked_add(advance).ok_or(LedgerError::ArithmeticOverflow)?;
            let borrower = &mut orders.by_borrower[buyer];
            borrower.offer_before_panic = approved[buyer];
            borrower.credit_approved = advance;
            borrower.credit_drawn = advance;
            borrower.paid = paid;
            for (seller, payment) in payments.into_iter().enumerate() {
                let price = prices[seller];
                let asset = &mut orders.by_asset[usize::from(seller == SectorId::Construction as usize)];
                let full = full_invoices[buyer][seller];
                let available = invoices[buyer][seller];
                // Within a buyer's order, bills up to the replacement quantity
                // replace worn-out capital. Extra paid units expand capacity.
                let replacement = full.checked_mul_rate(self.replacement_share[buyer])
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let replacement_available = available.min(replacement);
                let replacement_paid = payment.min(replacement);
                for (stage, order, reserved, paid) in [
                    (&mut asset.replacement, replacement, replacement_available, replacement_paid),
                    (&mut asset.expansion, full - replacement, available - replacement_available, payment - replacement_paid),
                ] {
                    stage.ordered = stage.ordered.checked_add(order).ok_or(LedgerError::ArithmeticOverflow)?;
                    stage.available = stage.available.checked_add(reserved).ok_or(LedgerError::ArithmeticOverflow)?;
                    stage.paid = stage.paid.checked_add(paid).ok_or(LedgerError::ArithmeticOverflow)?;
                    if paid > Money::ZERO {
                        let delivered = paid.to_f64() / price;
                        stage.delivered_goods += delivered;
                        stage.installed += delivered / self.goods_per_installed_unit;
                    }
                }
                if payment > Money::ZERO {
                    let delivered = payment.to_f64() / price;
                    borrower.delivered_goods += delivered;
                    sales[seller] = sales[seller].checked_add(payment).ok_or(LedgerError::ArithmeticOverflow)?;
                    installed[buyer] += delivered / self.goods_per_installed_unit;
                    inventory[seller] = (inventory[seller] - delivered).max(0.0);
                }
            }
            borrower.installed = installed[buyer];
        }
        orders.installed_capital = installed.iter().sum();
        Ok(CapitalPurchases { flows: orders, installed, sales, panic_withheld })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpaid_capital_reservations_return_to_affordable_orders() {
        let suite = crate::PresetSuite::by_id("reality_policy_candidate").unwrap();
        let terms = suite.physics.capital_settlement.unwrap();
        let supplier = 0;
        let borrower = 1;
        let cash_buyer = 2;
        let mut quantity = [[0.0; NUM_SECTORS]; NUM_SECTORS];
        quantity[supplier][borrower] = 12.0;
        quantity[supplier][cash_buyer] = 12.0;
        let orders = CapitalOrders {
            quantity, unit_cost: [1.0; NUM_SECTORS], goods_per_installed_unit: 1.0,
            replacement_share: [0.5; NUM_SECTORS], structures_value_share: [0.0; NUM_SECTORS],
            depreciation_rate: 0.008,
        };

        for (credit_limit, installed_by_borrower) in [(6.0, 6.0), (3.0, 3.0), (0.0, 0.0)] {
            let mut ledger = SfcLedger::new_balanced([1000.0; NUM_SECTORS]);
            let reserve = ledger.firm_deposits;
            ledger.transfer_deposits(crate::Account::Government, crate::Account::Firm(cash_buyer), Money::from_f64(12.0));
            let opening = ledger.firm_deposits;
            let opening_debt = ledger.bank_loans;
            let mut inventory = [0.0; NUM_SECTORS];
            inventory[supplier] = 12.0;
            let mut operating_cash = [Money::ZERO; NUM_SECTORS];
            operating_cash[borrower] = Money::from_f64(100.0);
            let purchases = orders.settle(
                &mut ledger, &mut inventory, [0.5; NUM_SECTORS], [1.0; NUM_SECTORS], reserve,
                operating_cash, terms, CapitalCredit {
                    total_limit: Money::from_f64(credit_limit), ordinary_limit: None,
                    panic_approval_share: 1.0, nominal_rate: 0.04,
                    collateral_multiplier: 1.0, unpaid_debt_service: [Money::ZERO; NUM_SECTORS],
                }, 1,
            ).unwrap();

            let cash_purchase = 12.0 - installed_by_borrower;
            let advance = Money::from_f64(installed_by_borrower);
            assert_eq!(purchases.flows.ordered, Money::from_f64(24.0));
            assert_eq!(purchases.flows.deliverable, Money::from_f64(12.0));
            assert_eq!(purchases.flows.paid, Money::from_f64(12.0));
            assert_eq!(purchases.flows.reallocated, Money::from_f64(6.0 - installed_by_borrower));
            assert_eq!(purchases.flows.self_funded, Money::from_f64(cash_purchase));
            assert_eq!(purchases.flows.loan_originations, advance);
            let borrower_flows = purchases.flows.by_borrower[borrower];
            assert_eq!(borrower_flows.credit_application, Money::from_f64(6.0));
            assert_eq!(borrower_flows.offer_before_panic, advance);
            assert_eq!(borrower_flows.credit_approved, advance);
            assert_eq!(borrower_flows.credit_drawn, advance);
            let [equipment, structures] = purchases.flows.by_asset;
            assert_eq!(structures.replacement.ordered, Money::ZERO);
            assert_eq!(equipment.replacement.ordered, Money::from_f64(12.0));
            assert_eq!(equipment.replacement.paid, Money::from_f64(6.0 + installed_by_borrower));
            assert_eq!(equipment.expansion.available, Money::ZERO);
            assert_eq!(equipment.expansion.paid, Money::from_f64(6.0 - installed_by_borrower));
            assert_eq!(equipment.expansion.delivered_goods, 6.0 - installed_by_borrower);
            assert_eq!(purchases.installed[borrower], installed_by_borrower);
            assert_eq!(purchases.installed[cash_buyer], cash_purchase);
            assert_eq!(inventory[supplier], 0.0);
            assert_eq!(ledger.firm_deposits[supplier] - opening[supplier], Money::from_f64(12.0));
            assert_eq!(opening[cash_buyer] - ledger.firm_deposits[cash_buyer], Money::from_f64(cash_purchase));
            assert_eq!(ledger.firm_deposits[borrower], opening[borrower]);
            assert_eq!(ledger.bank_loans[borrower] - opening_debt[borrower], advance);
            assert_eq!(ledger.total_capital_loan_balance().unwrap(), advance);
            assert_eq!(ledger.net_financial_assets_raw().unwrap(), 0);
        }
    }
}
