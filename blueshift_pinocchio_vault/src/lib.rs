#![no_std]

use pinocchio::{
    AccountView,
    address::Address,
    entrypoint,
    nostd_panic_handler,
    error::ProgramError,
    ProgramResult,
    cpi::{Seed, Signer}
};
use pinocchio_system::instructions::Transfer;
use core::mem::size_of;

// 1. 设置程序 ID
pub const ID: Address = Address::new_from_array([
    0x0f, 0x1e, 0x6b, 0x14, 0x21, 0xc0, 0x4a, 0x07,
    0x04, 0x31, 0x26, 0x5c, 0x19, 0xc5, 0xbb, 0xee,
    0x19, 0x92, 0xba, 0xe8, 0xaf, 0xd1, 0xcd, 0x07,
    0x8e, 0xf8, 0xaf, 0x70, 0x47, 0xdc, 0x11, 0xf7,
]);

entrypoint!(process_instruction);
nostd_panic_handler!();

fn process_instruction(
    _program_id: &Address,
    accounts: &[AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    match instruction_data.split_first() {
        Some((Deposit::DISCRIMINATOR, data)) => Deposit::try_from((data, accounts))?.process(),
        Some((Withdraw::DISCRIMINATOR, _)) => Withdraw::try_from(accounts)?.process(),
        _ => Err(ProgramError::InvalidInstructionData),
    }
}

// --- 存款指令 (Deposit) ---

pub struct DepositAccounts<'a> {
    pub owner: &'a AccountView,
    pub vault: &'a AccountView,
}

impl<'a> TryFrom<&'a [AccountView]> for DepositAccounts<'a> {
    type Error = ProgramError;
    fn try_from(accounts: &'a [AccountView]) -> Result<Self, Self::Error> {
        let [owner, vault, _] = accounts else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };

        unsafe {
            if !owner.is_signer() {
                return Err(ProgramError::MissingRequiredSignature);
            }

            if vault.owner().ne(&pinocchio_system::ID) {
                return Err(ProgramError::InvalidAccountOwner);
            }
            
            if vault.lamports() != 0 {
                return Err(ProgramError::AccountAlreadyInitialized);
            }
        }

        let (vault_key, _) = Address::find_program_address(
            &[b"vault", owner.address().as_ref()], 
            &ID
        );
        
        if vault.address().ne(&vault_key) {
            return Err(ProgramError::InvalidSeeds);
        }

        Ok(Self { owner, vault })
    }
}

pub struct DepositInstructionData {
    pub amount: u64,
}

impl TryFrom<&[u8]> for DepositInstructionData {
    type Error = ProgramError;
    fn try_from(data: &[u8]) -> Result<Self, Self::Error> {
        if data.len() != size_of::<u64>() {
            return Err(ProgramError::InvalidInstructionData);
        }
        let amount = u64::from_le_bytes(data.try_into().unwrap());
        if amount == 0 {
            return Err(ProgramError::InvalidInstructionData);
        }
        Ok(Self { amount })
    }
}

pub struct Deposit<'a> {
    pub accounts: DepositAccounts<'a>,
    pub instruction_data: DepositInstructionData,
}

impl<'a> TryFrom<(&'a [u8], &'a [AccountView])> for Deposit<'a> {
    type Error = ProgramError;
    fn try_from((data, accounts): (&'a [u8], &'a [AccountView])) -> Result<Self, Self::Error> {
        Ok(Self {
            accounts: DepositAccounts::try_from(accounts)?,
            instruction_data: DepositInstructionData::try_from(data)?,
        })
    }
}

impl<'a> Deposit<'a> {
    pub const DISCRIMINATOR: &'a u8 = &0;
    pub fn process(&mut self) -> ProgramResult {
        Transfer {
            from: self.accounts.owner,
            to: self.accounts.vault,
            lamports: self.instruction_data.amount,
        }
        .invoke()?;
        Ok(())
    }
}

// --- 取款指令 (Withdraw) ---

pub struct WithdrawAccounts<'a> {
    pub owner: &'a AccountView,
    pub vault: &'a AccountView,
    pub bumps: [u8; 1],
}

impl<'a> TryFrom<&'a [AccountView]> for WithdrawAccounts<'a> {
    type Error = ProgramError;
    fn try_from(accounts: &'a [AccountView]) -> Result<Self, Self::Error> {
        let [owner, vault, _] = accounts else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };

        unsafe {
            if !owner.is_signer() {
                return Err(ProgramError::MissingRequiredSignature);
            }

            if vault.owner().ne(&pinocchio_system::ID) {
                return Err(ProgramError::InvalidAccountOwner);
            }

            if vault.lamports() == 0 {
                return Err(ProgramError::InsufficientFunds);
            }
        }

        let (vault_key, bump) = Address::find_program_address(
            &[b"vault", owner.address().as_ref()], 
            &ID
        );
        
        if vault.address().ne(&vault_key) {
            return Err(ProgramError::InvalidSeeds);
        }

        Ok(Self { owner, vault, bumps: [bump] })
    }
}

pub struct Withdraw<'a> {
    pub accounts: WithdrawAccounts<'a>,
}

impl<'a> TryFrom<&'a [AccountView]> for Withdraw<'a> {
    type Error = ProgramError;
    fn try_from(accounts: &'a [AccountView]) -> Result<Self, Self::Error> {
        Ok(Self {
            accounts: WithdrawAccounts::try_from(accounts)?,
        })
    }
}

impl<'a> Withdraw<'a> {
    pub const DISCRIMINATOR: &'a u8 = &1;
    pub fn process(&mut self) -> ProgramResult {
        let seeds = [
            Seed::from(b"vault"),
            Seed::from(self.accounts.owner.address().as_ref()),
            Seed::from(&self.accounts.bumps),
        ];
        let signers = [Signer::from(&seeds)];

        let amount = unsafe { self.accounts.vault.lamports() };

        Transfer {
            from: self.accounts.vault,
            to: self.accounts.owner,
            lamports: amount,
        }
        .invoke_signed(&signers)?;
        Ok(())
    }
}