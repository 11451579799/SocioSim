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
    pub self_funded: Money,
    pub loan_originations: Money,
    pub principal_scheduled: Money,
    pub principal_repaid: Money,
    pub principal_written_off: Money,
    pub outstanding_principal: Money,
    pub installed_capital: f64,
    pub opening_replacement_cost: f64,
    pub replacement_cost_depreciation: f64,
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
    pub(crate) fn from_opening_stock(
        capital: [f64; NUM_SECTORS],
        investment_rates: [f64; NUM_SECTORS],
        input_weights: &[[f64; NUM_SECTORS]; NUM_SECTORS],
        prices: [f64; NUM_SECTORS],
        legacy_unit_cost: f64,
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
        Self { quantity, unit_cost, goods_per_installed_unit }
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
        let mut invoices = [[Money::ZERO; NUM_SECTORS]; NUM_SECTORS];
        let mut own = [Money::ZERO; NUM_SECTORS];
        let mut eligible = [Money::ZERO; NUM_SECTORS];
        for (buyer, invoice) in invoices.iter_mut().enumerate() {
            for (seller, price) in prices.iter().copied().enumerate() {
                let ordered = self.quantity[seller][buyer];
                // Round down at the invoice line, so payment never buys more than the reserved quantity.
                let charge = |quantity: f64| Money::checked_from_rounded_raw(
                    (quantity * price * MONEY_SCALE as f64).floor(),
                ).ok_or(LedgerError::ArithmeticOverflow);
                orders.ordered = orders.ordered.checked_add(charge(ordered)?)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                invoice[seller] = charge(ordered * fill[seller])?;
            }
            let due = SfcLedger::checked_sum(*invoice)?;
            orders.deliverable = orders.deliverable.checked_add(due).ok_or(LedgerError::ArithmeticOverflow)?;
            own[buyer] = ledger.firm_deposits[buyer].checked_sub(payroll_reserve[buyer])
                .ok_or(LedgerError::ArithmeticOverflow)?.max_zero().min(due);
            let desired_advance = due.checked_mul_rate(terms.target_financed_share.unwrap_or(0.0))
                .ok_or(LedgerError::ArithmeticOverflow)?.max(due - own[buyer]);
            if credit.total_limit == Money::ZERO || desired_advance == Money::ZERO || credit.unpaid_debt_service[buyer] > Money::ZERO {
                continue;
            }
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
            let headroom = secured_limit.min(affordable_principal).checked_sub(debt)
                .ok_or(LedgerError::ArithmeticOverflow)?.max_zero();
            eligible[buyer] = desired_advance.min(headroom);
        }

        if let Some(ordinary_limit) = credit.ordinary_limit {
            let ordinary = std::array::from_fn(|buyer| {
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
        for (buyer, invoices) in invoices.into_iter().enumerate() {
            let advance = approved[buyer].checked_mul_rate(credit.panic_approval_share)
                .ok_or(LedgerError::ArithmeticOverflow)?.min(approved[buyer]);
            panic_withheld = approved[buyer].checked_sub(advance)
                .and_then(|withheld| panic_withheld.checked_add(withheld))
                .ok_or(LedgerError::ArithmeticOverflow)?;
            let due = SfcLedger::checked_sum(invoices)?;
            let self_funded = own[buyer].min(due - advance);
            let budget = self_funded.checked_add(advance).ok_or(LedgerError::ArithmeticOverflow)?;
            let payments = pro_rata_credit_allocation(invoices, budget)?;
            let paid = SfcLedger::checked_sum(payments)?;
            ledger.post_capital_purchase(buyer, payments, advance, tick.saturating_add(terms.term_months))?;
            orders.paid = orders.paid.checked_add(paid).ok_or(LedgerError::ArithmeticOverflow)?;
            orders.self_funded = orders.self_funded.checked_add(self_funded).ok_or(LedgerError::ArithmeticOverflow)?;
            orders.loan_originations = orders.loan_originations.checked_add(advance).ok_or(LedgerError::ArithmeticOverflow)?;
            for (seller, payment) in payments.into_iter().enumerate() {
                if payment > Money::ZERO {
                    let delivered = payment.to_f64() / prices[seller];
                    sales[seller] = sales[seller].checked_add(payment).ok_or(LedgerError::ArithmeticOverflow)?;
                    installed[buyer] += delivered / self.goods_per_installed_unit;
                    inventory[seller] = (inventory[seller] - delivered).max(0.0);
                }
            }
        }
        orders.installed_capital = installed.iter().sum();
        Ok(CapitalPurchases { flows: orders, installed, sales, panic_withheld })
    }
}
