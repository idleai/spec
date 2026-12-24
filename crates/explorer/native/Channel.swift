import Darwin
import Foundation

/// One connection on the paired CoreDevice tunnel. Close the listener before
/// the session begins. The two peers each get a different one-use proof.
struct Channel: Sendable {
    enum Failure: Error {
        case configuration, bindTunnel, acceptTimeout, transport, frame, authentication
    }

    private let file: FileHandle
    private static let maxSize = 256 * 1024

    static func open() throws -> Channel {
        let env = ProcessInfo.processInfo.environment
        guard let ip = env["EXPLORER_ADDRESS"], let port = UInt16(env["EXPLORER_PORT"] ?? ""),
              let phone = env["EXPLORER_PHONE"], let host = env["EXPLORER_HOST"],
              phone.count == 64, host.count == 64 else { throw Failure.configuration }

        var address = sockaddr_in6()
        address.sin6_len = UInt8(MemoryLayout<sockaddr_in6>.size)
        address.sin6_family = sa_family_t(AF_INET6)
        address.sin6_port = port.bigEndian
        guard inet_pton(AF_INET6, ip, &address.sin6_addr) == 1,
              address.sin6_addr.__u6_addr.__u6_addr8.0 & 0xfe == 0xfc else {
            throw Failure.configuration
        }

        let listener = socket(AF_INET6, SOCK_STREAM, 0)
        guard listener >= 0 else { throw Failure.transport }
        defer { close(listener) }
        let status = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                bind(listener, $0, socklen_t(MemoryLayout<sockaddr_in6>.size))
            }
        }
        guard status == 0, listen(listener, 1) == 0 else { throw Failure.bindTunnel }
        var ready = pollfd(fd: listener, events: Int16(POLLIN), revents: 0)
        guard poll(&ready, 1, 60_000) == 1 else { throw Failure.acceptTimeout }
        let fd = accept(listener, nil, nil)
        guard fd >= 0 else { throw Failure.transport }
        let channel = Channel(file: FileHandle(fileDescriptor: fd, closeOnDealloc: true))
        var on: Int32 = 1
        var timeout = timeval(tv_sec: 10, tv_usec: 0)
        let size = socklen_t(MemoryLayout<timeval>.size)
        guard setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, 4) == 0,
              setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &timeout, size) == 0,
              setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &timeout, size) == 0 else {
            throw Failure.transport
        }
        try channel.write(Data(phone.utf8))
        guard try channel.read() == Data(host.utf8) else { throw Failure.authentication }
        timeout.tv_sec = 330  // Allow a long reasoning request between observations.
        guard setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &timeout, size) == 0 else {
            throw Failure.transport
        }
        return channel
    }

    private func exact(_ count: Int) throws -> Data {
        var data = Data()
        while data.count < count {
            guard let chunk = try file.read(upToCount: count - data.count), !chunk.isEmpty else {
                throw Failure.transport
            }
            data.append(chunk)
        }
        return data
    }

    func read() throws -> Data {
        let length = try exact(4).withUnsafeBytes { $0.loadUnaligned(as: UInt32.self).bigEndian }
        guard (1...Self.maxSize).contains(Int(length)) else { throw Failure.frame }
        return try exact(Int(length))
    }

    func write(_ data: Data) throws {
        try writeFrame(data, limit: Self.maxSize)
    }

    func writePNG(_ data: Data) throws {
        try writeFrame(data, limit: 16 * 1024 * 1024)
    }

    private func writeFrame(_ data: Data, limit: Int) throws {
        guard (1...limit).contains(data.count) else { throw Failure.frame }
        var length = UInt32(data.count).bigEndian
        try file.write(contentsOf: withUnsafeBytes(of: &length) { Data($0) } + data)
    }
}
