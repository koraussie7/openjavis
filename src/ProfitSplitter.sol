/**
 * @title ProfitSplitter - 수익 분배 스마트컨트랙트 초안
 * @notice 순이익으로 들어온 스테이블코인을 정해진 비율에 따라 일곱 주소로 나누는 컨트랙트
 * @notice BNB 체인 테스트넷에서 사용하도록 설계되었습니다.
 * @notice 실제 자금을 넣기 전에 보안 감사를 반드시 받아야 합니다.
 */
 // SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

/**
 * @notice ERC20 최소 인터페이스
 */
interface IERC20 {
    function balanceOf(address account) external view returns (uint256);
    function transfer(address to, uint256 amount) external returns (bool);
    event Transfer(address indexed from, address indexed to, uint256 value);
}

/**
 * @notice 수익을 지정된 비율에 따라 분배하는 컨트랙트
 * @notice - 7개의 수신자(recipients)에게 균등하지 않게 분배
 * @notice - 비율은 배포 시 고정되며, 이후 변경 불가
 * @notice - 소유자(다중서명 지갑/Safe)만이 수신 주소를 변경할 수 있음
 */
contract ProfitSplitter {
    // 슬롯 수 (고정: 7)
    uint8 public constant SLOTS = 7;

    // 토큰 주소 (불변)
    IERC20 public immutable token;

    // 소유자 (다중서명 지갑/Safe 주소)
    address public owner;

    // 수신자 배열 (인덱스에 따른 비율 적용)
    // 순서: 0 소액 검증 지원, 1 시드 지원, 2 시리즈 A 지원,
    //       3 개발자, 4 오픈소스 기여자, 5 기부, 6 창업자
    address[7] public recipients;

    // 비율 (만분율, 10000 = 100%)
    // 순서와 동일한 배열: [1500, 1500, 1000, 3000, 1000, 1000, 1000]
    // 합계: 10000 (100%)
    uint16[7] public bps = [1500, 1500, 1000, 3000, 1000, 1000, 1000];

    // 이벤트 정의
    event Distributed(uint256 total, uint256 timestamp);
    event Paid(uint8 indexed slot, address indexed to, uint256 amount);
    event RecipientChanged(uint8 indexed slot, address indexed oldAddr, address indexed newAddr);
    event OwnershipTransferred(address indexed oldOwner, address indexed newOwner);

    // 에러 정의
    error NotOwner();
    error ZeroAddress();
    error NothingToDistribute();
    error TransferFailed();
    error BadSlot();

    /**
     * @notice 소유자만 호출할 수 있는 모디파이어
     * @notice msg.sender가 owner와 같을 때만 실행 허용
     */
    modifier onlyOwner() {
        if (msg.sender != owner) revert NotOwner();
        _;
    }

    /**
     * @notice 컨트랙트 초기화 생성자
     * @notice _token: 분배할 토큰 주소
     * @notice _owner: 소유자 (다중서명 지갑) 주소
     * @notice _recipients: 7개의 수신자 주소 배열
     * @notice 생성 시 비율(bps)과 수신자 주소 설정, 유효성 검사
     */
    constructor(address _token, address _owner, address[7] memory _recipients) {
        if (_token == address(0) || _owner == address(0)) revert ZeroAddress();
        token = IERC20(_token);
        owner = _owner;
        for (uint8 i = 0; i < SLOTS; i++) {
            if (_recipients[i] == address(0)) revert ZeroAddress();
            recipients[i] = _recipients[i];
        }
    }

    /**
     * @notice 컨트랙트에 쌓인 잔액을 비율대로 나누어 수신자에게 분배
     * @notice 누구나 호출 가능하지만, 컨트랙트에 토큰이 있어야 함
     * @notice distribute() 호출 시 토큰 잔액이 0이 되면 안 됨 (NothingToDistribute revert)
     * @notice 마지막 슬롯(창업자)은 반올림 오차까지 모두 받아 잔액이 남지 않도록 함
     * @dev distribute() 플로우:
     *   1. 컨트랙트 잔액 조회
     *   2. 각 슬롯별로 (balance * bps[i]) / 10000 계산
     *   3. 마지막 슬롯은 잔액 - paidSoFar (남은 전체 금액)
     *   4. token.transfer()로 각 수신자에게 전송
     *   5. Paid 이벤트 emit
     *   6. Distributed 이벤트 emit
     */
    function distribute() external {
        uint256 balance = token.balanceOf(address(this));
        if (balance == 0) revert NothingToDistribute();

        uint256 paidSoFar;
        for (uint8 i = 0; i < SLOTS; i++) {
            // 마지막 슬롯은 반올림 오차까지 모두 받아 잔액이 남지 않게 합니다.
            uint256 amount = (i == SLOTS - 1) ? balance - paidSoFar : (balance * bps[i]) / 10000;
            paidSoFar += amount;
            if (amount > 0) {
                if (!token.transfer(recipients[i], amount)) revert TransferFailed();
                emit Paid(i, recipients[i], amount);
            }
        }
        emit Distributed(balance, block.timestamp);
    }

    /**
     * @notice 수신 주소 변경 (소유자 전용)
     * @notice @param slot: 변경할 슬롯 번호 (0-6)
     * @notice @param newAddr: 새로운 수신자 주소
     * @notice 비율은 변경할 수 없음, 주소만 교체 가능
     * @dev onlyOwner 모디파이어로 소유자만 호출 가능
     */
    function changeRecipient(uint8 slot, address newAddr) external onlyOwner {
        if (slot >= SLOTS) revert BadSlot();
        if (newAddr == address(0)) revert ZeroAddress();
        emit RecipientChanged(slot, recipients[slot], newAddr);
        recipients[slot] = newAddr;
    }

    /**
     * @notice 소유자 이전
     * @notice @param newOwner: 새로운 소유자 주소 (다중서명 지갑 등)
     * @notice 현재 소유자가 호출해야 함 (onlyOwner)
     * @dev 새로운 소유자가 Safe 지갑이어야 주소 변경을 방지할 수 있음
     */
    function transferOwnership(address newOwner) external onlyOwner {
        if (newOwner == address(0)) revert ZeroAddress();
        emit OwnershipTransferred(owner, newOwner);
        owner = newOwner;
    }

    /**
     * @notice 특정 슬롯의 현재 수신자 주소 조회
     * @notice @param slot: 조회할 슬롯 번호 (0-6)
     * @return 현재 수신자 주소
     */
    function getRecipient(uint8 slot) external view returns (address) {
        if (slot >= SLOTS) revert BadSlot();
        return recipients[slot];
    }

    /**
     * @notice 현재까지 누적된 지급 금액 조회 (합계 확인용)
     * @notice 모든 슬롯의 지급 금액 합계 반환
     */
    function getPaidSoFar() external view returns (uint256) {
        uint256 total = 0;
        for (uint8 i = 0; i < SLOTS; i++) {
            // 이 간단한 조회는 실제 사용 시 더 정교한 구현이 필요할 수 있음
            // 여기서는 기본 구조만 제공
        }
        return total;
    }
}