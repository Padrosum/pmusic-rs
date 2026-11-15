//! Terminal blackjack mini oyunu (Go `internal/blackjack/game.go` karşılığı).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suit {
    Spades,
    Hearts,
    Diamonds,
    Clubs,
}

impl Suit {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Spades => "♠",
            Self::Hearts => "♥",
            Self::Diamonds => "♦",
            Self::Clubs => "♣",
        }
    }
    pub fn is_red(self) -> bool {
        matches!(self, Self::Hearts | Self::Diamonds)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rank {
    Ace,
    Number(u8),
    Jack,
    Queen,
    King,
}

impl Rank {
    pub fn label(self) -> String {
        match self {
            Self::Ace => "A".into(),
            Self::Number(10) => "10".into(),
            Self::Number(n) => n.to_string(),
            Self::Jack => "J".into(),
            Self::Queen => "Q".into(),
            Self::King => "K".into(),
        }
    }
    pub fn value(self) -> u8 {
        match self {
            Self::Ace => 1,
            Self::Number(n) => n,
            Self::Jack | Self::Queen | Self::King => 10,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub suit: Suit,
    pub rank: Rank,
    pub hidden: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Menu,
    Playing,
    Dealer,
    Result,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultKind {
    None,
    Win,
    Lose,
    Push,
    Blackjack,
    Bust,
    DealerBust,
}

pub struct Game {
    deck: Vec<Card>,
    pub player_hand: Vec<Card>,
    pub dealer_hand: Vec<Card>,
    pub balance: i32,
    pub bet: i32,
    pub phase: Phase,
    pub result: ResultKind,
    pub message: String,
    pub doubled_down: bool,
    seed: u64,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    pub fn new() -> Self {
        let mut game = Self {
            deck: Vec::new(),
            player_hand: Vec::new(),
            dealer_hand: Vec::new(),
            balance: 1000,
            bet: 50,
            phase: Phase::Menu,
            result: ResultKind::None,
            message: "Set your bet [+/-] and deal [n]".into(),
            doubled_down: false,
            seed: seed_now(),
        };
        game.build_deck();
        game
    }

    fn build_deck(&mut self) {
        let mut deck = Vec::with_capacity(52);
        for suit in [Suit::Spades, Suit::Hearts, Suit::Diamonds, Suit::Clubs] {
            deck.push(Card {
                suit,
                rank: Rank::Ace,
                hidden: false,
            });
            for rank in 2..=10 {
                deck.push(Card {
                    suit,
                    rank: Rank::Number(rank),
                    hidden: false,
                });
            }
            deck.push(Card {
                suit,
                rank: Rank::Jack,
                hidden: false,
            });
            deck.push(Card {
                suit,
                rank: Rank::Queen,
                hidden: false,
            });
            deck.push(Card {
                suit,
                rank: Rank::King,
                hidden: false,
            });
        }
        // Xorshift Fisher-Yates. This is a casual mini-game, not security code.
        for i in (1..deck.len()).rev() {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            deck.swap(i, self.seed as usize % (i + 1));
        }
        self.deck = deck;
    }

    fn draw(&mut self) -> Card {
        if self.deck.is_empty() {
            self.build_deck();
        }
        self.deck.pop().unwrap()
    }

    pub fn player_value(&self) -> u8 {
        hand_value(&self.player_hand)
    }
    pub fn dealer_value(&self) -> u8 {
        hand_value(&self.dealer_hand)
    }
    pub fn dealer_visible_value(&self) -> u8 {
        hand_value(
            &self
                .dealer_hand
                .iter()
                .copied()
                .filter(|c| !c.hidden)
                .collect::<Vec<_>>(),
        )
    }

    pub fn deal(&mut self) {
        self.bet = self.bet.max(10).min(self.balance.max(0));
        if self.deck.len() < 10 {
            self.build_deck();
        }
        self.player_hand = vec![self.draw(), self.draw()];
        let visible = self.draw();
        let mut hole = self.draw();
        hole.hidden = true;
        self.dealer_hand = vec![visible, hole];
        self.doubled_down = false;
        self.result = ResultKind::None;
        let player_blackjack = is_blackjack(&self.player_hand);
        let dealer_blackjack = is_blackjack(
            &self
                .dealer_hand
                .iter()
                .copied()
                .map(|mut c| {
                    c.hidden = false;
                    c
                })
                .collect::<Vec<_>>(),
        );
        if player_blackjack && dealer_blackjack {
            self.reveal();
            self.result = ResultKind::Push;
            self.message = "Both blackjack! Push.".into();
            self.phase = Phase::Result;
        } else if player_blackjack {
            self.reveal();
            self.result = ResultKind::Blackjack;
            self.balance += self.bet * 3 / 2;
            self.message = format!("♠ BLACKJACK! +{} win!", money(self.bet * 3 / 2));
            self.phase = Phase::Result;
        } else {
            self.phase = Phase::Playing;
            self.message = "[h]it  [s]tand  [d]ouble".into();
        }
    }

    pub fn hit(&mut self) {
        if self.phase != Phase::Playing {
            return;
        }
        let card = self.draw();
        self.player_hand.push(card);
        if self.player_value() > 21 {
            self.reveal();
            self.result = ResultKind::Bust;
            self.balance = (self.balance - self.bet).max(0);
            self.phase = Phase::Result;
            self.message = format!("Bust! -{}  [n] new hand", money(self.bet));
        }
    }

    pub fn stand(&mut self) {
        if self.phase != Phase::Playing {
            return;
        }
        self.reveal();
        while self.dealer_value() < 17 {
            let card = self.draw();
            self.dealer_hand.push(card);
        }
        self.settle();
    }

    pub fn double(&mut self) {
        if self.phase != Phase::Playing || self.player_hand.len() != 2 {
            return;
        }
        let original = self.bet;
        self.bet = (self.bet * 2).min(self.balance);
        self.doubled_down = true;
        let card = self.draw();
        self.player_hand.push(card);
        if self.player_value() > 21 {
            self.reveal();
            self.result = ResultKind::Bust;
            self.balance = (self.balance - self.bet).max(0);
            self.phase = Phase::Result;
            self.message = format!("Double — Bust! -{}  [n] new hand", money(self.bet));
            self.bet = original;
            return;
        }
        self.reveal();
        while self.dealer_value() < 17 {
            let card = self.draw();
            self.dealer_hand.push(card);
        }
        self.settle();
        self.bet = original;
    }

    fn settle(&mut self) {
        let player = self.player_value();
        let dealer = self.dealer_value();
        if dealer > 21 {
            self.result = ResultKind::DealerBust;
            self.balance += self.bet;
            self.message = format!("Dealer bust! +{}  [n] new hand", money(self.bet));
        } else if player > dealer {
            self.result = ResultKind::Win;
            self.balance += self.bet;
            self.message = format!("You win! +{}  [n] new hand", money(self.bet));
        } else if dealer > player {
            self.result = ResultKind::Lose;
            self.balance = (self.balance - self.bet).max(0);
            self.message = format!("You lose! -{}  [n] new hand", money(self.bet));
        } else {
            self.result = ResultKind::Push;
            self.message = "Push! Bet returned.  [n] new hand".into();
        }
        self.phase = Phase::Result;
    }

    fn reveal(&mut self) {
        for card in &mut self.dealer_hand {
            card.hidden = false;
        }
    }

    pub fn adjust_bet(&mut self, delta: i32) {
        if !matches!(self.phase, Phase::Menu | Phase::Result) {
            return;
        }
        if self.balance <= 0 {
            self.bet = 0;
            return;
        }
        self.bet = (self.bet + delta).clamp(10, self.balance);
    }

    pub fn new_round(&mut self) {
        if self.balance <= 0 {
            self.balance = 1000;
            self.bet = 50;
            self.build_deck();
            self.message = "Starting over! Set your bet [+/-] and deal [n]".into();
        } else {
            self.bet = self.bet.min(self.balance);
            self.message = "Set your bet [+/-] and deal [n]".into();
        }
        self.player_hand.clear();
        self.dealer_hand.clear();
        self.result = ResultKind::None;
        self.phase = Phase::Menu;
    }
}

pub fn hand_value(cards: &[Card]) -> u8 {
    let mut total = 0u8;
    let mut aces = 0;
    for card in cards.iter().filter(|c| !c.hidden) {
        total = total.saturating_add(card.rank.value());
        if card.rank == Rank::Ace {
            aces += 1;
        }
    }
    while aces > 0 && total + 10 <= 21 {
        total += 10;
        aces -= 1;
    }
    total
}

fn is_blackjack(cards: &[Card]) -> bool {
    cards.len() == 2 && hand_value(cards) == 21
}
fn money(value: i32) -> String {
    format!("${value}")
}
fn seed_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
        | 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(rank: Rank) -> Card {
        Card {
            suit: Suit::Spades,
            rank,
            hidden: false,
        }
    }

    #[test]
    fn aces_are_soft_until_best_value() {
        assert_eq!(hand_value(&[card(Rank::Ace), card(Rank::Number(6))]), 17);
        assert_eq!(
            hand_value(&[
                card(Rank::Ace),
                card(Rank::Number(6)),
                card(Rank::Number(9))
            ]),
            16
        );
        assert_eq!(
            hand_value(&[card(Rank::Ace), card(Rank::Ace), card(Rank::Number(9))]),
            21
        );
    }

    #[test]
    fn deck_has_four_suits_and_52_cards() {
        let game = Game::new();
        assert_eq!(game.deck.len(), 52);
        assert_eq!(
            game.deck
                .iter()
                .filter(|card| card.rank == Rank::Ace)
                .count(),
            4
        );
    }

    #[test]
    fn bet_is_clamped_and_new_round_resets() {
        let mut game = Game::new();
        game.adjust_bet(10000);
        assert_eq!(game.bet, game.balance);
        game.balance = 0;
        game.new_round();
        assert_eq!(game.balance, 1000);
        assert_eq!(game.bet, 50);
        assert_eq!(game.phase, Phase::Menu);
    }

    #[test]
    fn hidden_card_does_not_count_until_revealed() {
        let mut hidden = card(Rank::King);
        hidden.hidden = true;
        assert_eq!(hand_value(&[card(Rank::Number(9)), hidden]), 9);
    }
}
