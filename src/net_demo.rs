//! Asynchronous multi-threaded TCP socket cluster verifying wire-level
//! convergence of Brace-Differential messages under out-of-order delivery
//! and a quiescent leaf undo (no causal dependents).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::brace::{LeftBrace, Rng64, UT16Mod64, UT_LEN};
use crate::protocol::{BdrsmReplica, BdrsmWireMsg};

fn encode_msg(msg: &BdrsmWireMsg<UT16Mod64>) -> Vec<u8> {
    let mut buf = Vec::with_capacity(16 + msg.deps.len() * 8 + UT_LEN * 8);
    buf.extend_from_slice(&(msg.sender as u32).to_le_bytes());
    buf.extend_from_slice(&msg.seq.to_le_bytes());
    buf.extend_from_slice(&(msg.deps.len() as u32).to_le_bytes());
    for &d in &msg.deps {
        buf.extend_from_slice(&d.to_le_bytes());
    }
    for &v in &msg.delta.data {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    buf
}

fn decode_msg(buf: &[u8]) -> BdrsmWireMsg<UT16Mod64> {
    let sender = u32::from_le_bytes(buf[0..4].try_into().unwrap()) as usize;
    let seq = u64::from_le_bytes(buf[4..12].try_into().unwrap());
    let num_deps = u32::from_le_bytes(buf[12..16].try_into().unwrap()) as usize;
    let mut off = 16;
    let mut deps = Vec::with_capacity(num_deps);
    for _ in 0..num_deps {
        deps.push(u64::from_le_bytes(buf[off..off + 8].try_into().unwrap()));
        off += 8;
    }
    let mut data = [0u64; UT_LEN];
    for v in &mut data {
        *v = u64::from_le_bytes(buf[off..off + 8].try_into().unwrap());
        off += 8;
    }
    BdrsmWireMsg {
        sender,
        seq,
        deps,
        delta: UT16Mod64 { data },
    }
}

pub fn run_tcp_cluster_demo() -> Result<usize, String> {
    const N: usize = 8;
    const WRITES_PER_NODE: usize = 10;
    let mut listeners = Vec::with_capacity(N);
    let mut addrs: Vec<SocketAddr> = Vec::with_capacity(N);

    for _ in 0..N {
        let l = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        addrs.push(l.local_addr().map_err(|e| e.to_string())?);
        listeners.push(l);
    }

    let states: Vec<Arc<Mutex<BdrsmReplica<UT16Mod64>>>> = (0..N)
        .map(|id| Arc::new(Mutex::new(BdrsmReplica::new(id, N, true))))
        .collect();

    // Phase 1: 8 nodes concurrently perform 10 non-Abelian writes each (80 total ops).
    // Node 0 receives (N-1)*10 = 70 remote msgs; nodes 1..7 receive 70 + 1 (Phase 2 leaf undo).
    let mut server_handles = Vec::with_capacity(N);
    for (id, listener) in listeners.into_iter().enumerate() {
        let rep = Arc::clone(&states[id]);
        let handle = thread::spawn(move || {
            let expected = (N - 1) * WRITES_PER_NODE + if id == 0 { 0 } else { 1 };
            let mut received = 0usize;
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut len_buf = [0u8; 4];
                if stream.read_exact(&mut len_buf).is_err() {
                    continue;
                }
                let len = u32::from_le_bytes(len_buf) as usize;
                let mut payload = vec![0u8; len];
                stream.read_exact(&mut payload).unwrap();
                let msg = decode_msg(&payload);
                rep.lock().unwrap().receive(msg);
                received += 1;
                if received >= expected {
                    break;
                }
            }
        });
        server_handles.push(handle);
    }

    let node0_last_delta: Arc<Mutex<Option<UT16Mod64>>> = Arc::new(Mutex::new(None));
    let mut writer_handles = Vec::with_capacity(N);
    for id in 0..N {
        let rep = Arc::clone(&states[id]);
        let peer_addrs = addrs.clone();
        let last_d_ref = Arc::clone(&node0_last_delta);
        let handle = thread::spawn(move || {
            let mut rng = Rng64::new(0x7C9_0000 + id as u64 * 997);
            for step in 0..WRITES_PER_NODE {
                let op = UT16Mod64::random(&mut rng);
                let msg = rep.lock().unwrap().local_write(&op);
                if id == 0 && step + 1 == WRITES_PER_NODE {
                    *last_d_ref.lock().unwrap() = Some(msg.delta.clone());
                }
                let bytes = encode_msg(&msg);
                let frame_len = (bytes.len() as u32).to_le_bytes();

                let mut peers: Vec<usize> = (0..N).filter(|&p| p != id).collect();
                for i in (1..peers.len()).rev() {
                    let j = rng.gen_range(i + 1);
                    peers.swap(i, j);
                }
                for p in peers {
                    if (rng.next_u64() % 4) == 0 {
                        thread::sleep(Duration::from_micros(150));
                    }
                    let mut conn = TcpStream::connect(peer_addrs[p]).unwrap();
                    conn.write_all(&frame_len).unwrap();
                    conn.write_all(&bytes).unwrap();
                }
            }
        });
        writer_handles.push(handle);
    }

    for h in writer_handles {
        h.join().map_err(|_| "Writer thread panicked".to_string())?;
    }

    // Wait briefly until all Phase 1 messages are delivered -> global quiescence!
    let expected_p1 = (N - 1) * WRITES_PER_NODE + WRITES_PER_NODE;
    loop {
        let all_done = states.iter().all(|s| s.lock().unwrap().applied_ops == expected_p1);
        if all_done {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }

    // Snapshot state after subtracting node 0's quiescent leaf op #9, to verify semantic undo!
    let d9 = node0_last_delta.lock().unwrap().take().unwrap();
    let expected_after_undo = states[0].lock().unwrap().state.sub(&d9);

    // Phase 2: Under global quiescence, node 0 undoes its true leaf op #9 and broadcasts -delta_9.
    let undo_msg = states[0].lock().unwrap().local_undo(&d9);
    let undo_bytes = encode_msg(&undo_msg);
    let undo_len = (undo_bytes.len() as u32).to_le_bytes();
    for p in 1..N {
        let mut conn = TcpStream::connect(addrs[p]).unwrap();
        conn.write_all(&undo_len).unwrap();
        conn.write_all(&undo_bytes).unwrap();
    }

    for h in server_handles {
        h.join().map_err(|_| "Server thread panicked".to_string())?;
    }

    for (id, st) in states.iter().enumerate() {
        let guard = st.lock().unwrap();
        if guard.state != expected_after_undo {
            return Err(format!("TCP Replica {id} failed semantic quiescent leaf undo!"));
        }
        if guard.pending_buffer_len() != 0 {
            return Err(format!(
                "TCP Replica {id} still has {} buffered msgs",
                guard.pending_buffer_len()
            ));
        }
    }

    Ok(N * WRITES_PER_NODE + 1)
}
