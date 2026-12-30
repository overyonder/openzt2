use crate::AssetId;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiFinanceTableCategoryDefinition {
    pub value_source: UiFinanceTableValueSource,
    pub label: AssetId,
    pub format: AssetId,
}

/// Economy value displayed by one authored finance-table row.
///
/// Source category spellings belong to source lowering. Runtime finance UI
/// reads one of these values directly from the monthly
/// finance record.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiFinanceTableValueSource {
    AdmissionsCount,
    AdmissionIncome,
    CashGrants,
    DonationIncome,
    FoodDrinkSales,
    RecyclingIncome,
    GiftSales,
    AnimalAdoption,
    AnimalUpkeep,
    Construction,
    Research,
    StaffSalaries,
    Upkeep,
    ClosingCash,
}
